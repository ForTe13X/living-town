use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use ktx2::{Format, Header, SupercompressionScheme};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetFormat {
    Bc7Srgb,
    Bc7Unorm,
    Bc5Unorm,
}

impl TargetFormat {
    pub fn vk_format(self) -> Format {
        match self {
            Self::Bc7Srgb => Format::BC7_SRGB_BLOCK,
            Self::Bc7Unorm => Format::BC7_UNORM_BLOCK,
            Self::Bc5Unorm => Format::BC5_UNORM_BLOCK,
        }
    }

    pub fn from_str_flag(s: &str) -> Result<Self, String> {
        match s {
            "bc7-srgb" | "BC7_SRGB" | "BC7_SRGB_BLOCK" => Ok(Self::Bc7Srgb),
            "bc7-unorm" | "BC7_UNORM" | "BC7_UNORM_BLOCK" => Ok(Self::Bc7Unorm),
            "bc5-unorm" | "BC5_UNORM" | "BC5_UNORM_BLOCK" => Ok(Self::Bc5Unorm),
            other => Err(format!("unsupported KTX2 target format `{other}`")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DecodedKtx2 {
    pub vk_format: u32,
    pub width: u32,
    pub height: u32,
    /// Mip levels (largest first) decoded to tightly packed RGBA8.
    pub levels_rgba: Vec<Vec<u8>>,
}

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Pad an RGBA8 image whose dimensions may be < 4 to at least 4x4 (and multiple of 4)
/// using edge replication so ISPC BCn encoders never read past buffer bounds.
fn pad_rgba_to_4x4(rgba: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let pw = w.max(4).div_ceil(4) * 4;
    let ph = h.max(4).div_ceil(4) * 4;
    if pw == w && ph == h {
        return (rgba.to_vec(), w, h);
    }
    let mut out = vec![0u8; (pw * ph * 4) as usize];
    for y in 0..ph {
        let sy = y.min(h.saturating_sub(1));
        for x in 0..pw {
            let sx = x.min(w.saturating_sub(1));
            let src_idx = ((sy * w + sx) * 4) as usize;
            let dst_idx = ((y * pw + x) * 4) as usize;
            out[dst_idx..dst_idx + 4].copy_from_slice(&rgba[src_idx..src_idx + 4]);
        }
    }
    (out, pw, ph)
}

fn pad_rg_to_4x4(rgba: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let pw = w.max(4).div_ceil(4) * 4;
    let ph = h.max(4).div_ceil(4) * 4;
    let mut out = vec![0u8; (pw * ph * 2) as usize];
    for y in 0..ph {
        let sy = y.min(h.saturating_sub(1));
        for x in 0..pw {
            let sx = x.min(w.saturating_sub(1));
            let src_idx = ((sy * w + sx) * 4) as usize;
            let dst_idx = ((y * pw + x) * 2) as usize;
            out[dst_idx] = rgba[src_idx];
            out[dst_idx + 1] = rgba[src_idx + 1];
        }
    }
    (out, pw, ph)
}

pub fn compress_mip_bc7(rgba: &[u8], w: u32, h: u32, preserve_alpha: bool, fast: bool) -> Vec<u8> {
    let (padded, pw, ph) = pad_rgba_to_4x4(rgba, w, h);
    let surface = intel_tex_2::RgbaSurface {
        data: &padded,
        width: pw,
        height: ph,
        stride: pw * 4,
    };
    let settings = match (preserve_alpha, fast) {
        (true, true) => intel_tex_2::bc7::alpha_fast_settings(),
        (true, false) => intel_tex_2::bc7::alpha_basic_settings(),
        (false, true) => intel_tex_2::bc7::opaque_fast_settings(),
        (false, false) => intel_tex_2::bc7::opaque_basic_settings(),
    };
    intel_tex_2::bc7::compress_blocks(&settings, &surface)
}

pub fn compress_mip_bc5(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (padded, pw, ph) = pad_rg_to_4x4(rgba, w, h);
    let surface = intel_tex_2::RgSurface {
        data: &padded,
        width: pw,
        height: ph,
        stride: pw * 2,
    };
    intel_tex_2::bc5::compress_blocks(&surface)
}

/// Encode a KTX2 binary buffer in memory from pre-encoded mip block buffers (largest level first).
/// When `zlib_supercompress` is true, each mip payload is Zlib-compressed (`SupercompressionScheme::ZLIB`).
pub fn encode_ktx2_blocks_to_vec(
    format: Format,
    width: u32,
    height: u32,
    levels_blocks: &[Vec<u8>],
    writer_name: &str,
    zlib_supercompress: bool,
) -> Result<Vec<u8>, String> {
    if levels_blocks.is_empty() {
        return Err("cannot write KTX2 with zero mip levels".into());
    }
    let (dfd_basic, type_size) = ktx2::dfd::Basic::from_format(format)
        .map_err(|e| format!("failed to build KTX2 DFD for {format:?}: {e}"))?;
    let dfd_block = ktx2::dfd::Block::Basic(dfd_basic).to_vec();
    let dfd_total = (4 + dfd_block.len()) as u32;
    let mut dfd_bytes = Vec::with_capacity(dfd_total as usize);
    dfd_bytes.extend_from_slice(&dfd_total.to_le_bytes());
    dfd_bytes.extend_from_slice(&dfd_block);

    let mut kvd_val = Vec::with_capacity(16 + writer_name.len());
    kvd_val.extend_from_slice(b"KTXwriter\0");
    kvd_val.extend_from_slice(writer_name.as_bytes());
    kvd_val.push(0);
    let mut kvd_bytes = Vec::with_capacity(4 + kvd_val.len() + 4);
    kvd_bytes.extend_from_slice(&(kvd_val.len() as u32).to_le_bytes());
    kvd_bytes.extend_from_slice(&kvd_val);
    while kvd_bytes.len() % 4 != 0 {
        kvd_bytes.push(0);
    }

    let level_count = levels_blocks.len();
    let index_bytes = 24 * level_count;
    let dfd_offset = Header::LENGTH + index_bytes;
    let kvd_offset = dfd_offset + dfd_bytes.len();
    // KTX2 specification requires level data alignment to max(texel/block_size, 4) when uncompressed,
    // and 16-byte alignment keeps BC7/BC5 blocks aligned on 16-byte boundaries.
    let mut data_offset = kvd_offset + kvd_bytes.len();
    let align = 16usize;
    let rem = data_offset % align;
    let kvd_pad = if rem == 0 { 0 } else { align - rem };
    data_offset += kvd_pad;

    let mut encoded_payloads: Vec<Vec<u8>> = Vec::with_capacity(level_count);
    for block_data in levels_blocks {
        if zlib_supercompress {
            let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
            enc.write_all(block_data)
                .map_err(|e| format!("zlib supercompress KTX2 mip failed: {e}"))?;
            let compressed = enc
                .finish()
                .map_err(|e| format!("zlib finish KTX2 mip failed: {e}"))?;
            encoded_payloads.push(compressed);
        } else {
            encoded_payloads.push(block_data.clone());
        }
    }

    let mut level_index = vec![[0u64; 3]; level_count];
    let mut payload_order: Vec<&[u8]> = Vec::with_capacity(level_count);
    let mut offset = data_offset as u64;
    // KTX2 stores smallest mip level first in the file payload.
    for level in (0..level_count).rev() {
        let uncompressed_len = levels_blocks[level].len() as u64;
        let stored_bytes = encoded_payloads[level].as_slice();
        let stored_len = stored_bytes.len() as u64;
        level_index[level] = [offset, stored_len, uncompressed_len];
        payload_order.push(stored_bytes);
        offset += stored_len;
    }

    let supercomp_u32 = if zlib_supercompress {
        SupercompressionScheme::ZLIB.value()
    } else {
        0u32
    };

    let mut out = Vec::with_capacity(offset as usize);
    // KTX2 Header (80 bytes)
    out.extend_from_slice(&[
        0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
    ]);
    out.extend_from_slice(&format.value().to_le_bytes());
    out.extend_from_slice(&type_size.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // pixelDepth
    out.extend_from_slice(&0u32.to_le_bytes()); // layerCount
    out.extend_from_slice(&1u32.to_le_bytes()); // faceCount
    out.extend_from_slice(&(level_count as u32).to_le_bytes());
    out.extend_from_slice(&supercomp_u32.to_le_bytes());
    out.extend_from_slice(&(dfd_offset as u32).to_le_bytes());
    out.extend_from_slice(&(dfd_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(kvd_offset as u32).to_le_bytes());
    out.extend_from_slice(&(kvd_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // sgdByteOffset
    out.extend_from_slice(&0u64.to_le_bytes()); // sgdByteLength

    for entry in &level_index {
        out.extend_from_slice(&entry[0].to_le_bytes());
        out.extend_from_slice(&entry[1].to_le_bytes());
        out.extend_from_slice(&entry[2].to_le_bytes());
    }
    out.extend_from_slice(&dfd_bytes);
    out.extend_from_slice(&kvd_bytes);
    out.resize(out.len() + kvd_pad, 0);
    for part in payload_order {
        out.extend_from_slice(part);
    }
    Ok(out)
}

/// Write a KTX2 file from pre-encoded mip block buffers (largest level first).
pub fn write_ktx2_blocks(
    path: &Path,
    format: Format,
    width: u32,
    height: u32,
    levels_blocks: &[Vec<u8>],
    writer_name: &str,
) -> Result<(), String> {
    let out = encode_ktx2_blocks_to_vec(format, width, height, levels_blocks, writer_name, false)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
    }
    fs::write(path, &out).map_err(|e| format!("failed to write {}: {e}", path.display()))
}

/// Generate a full RGBA8 mip chain using wrap-filtered Kaiser/tent-like Lanczos/box filter
/// in linear color space (when `is_srgb` is true).
pub fn build_rgba_mips(
    base_rgba: &[u8],
    width: u32,
    height: u32,
    is_srgb: bool,
) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels = Vec::new();
    let mut w = width;
    let mut h = height;

    // Convert to linear f32 working buffer
    let mut cur: Vec<[f32; 4]> = base_rgba
        .chunks_exact(4)
        .map(|px| {
            let r = px[0] as f32 / 255.0;
            let g = px[1] as f32 / 255.0;
            let b = px[2] as f32 / 255.0;
            let a = px[3] as f32 / 255.0;
            if is_srgb {
                [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a]
            } else {
                [r, g, b, a]
            }
        })
        .collect();

    loop {
        let mut bytes = Vec::with_capacity((w * h * 4) as usize);
        for px in &cur {
            let r = if is_srgb {
                linear_to_srgb(px[0])
            } else {
                px[0]
            };
            let g = if is_srgb {
                linear_to_srgb(px[1])
            } else {
                px[1]
            };
            let b = if is_srgb {
                linear_to_srgb(px[2])
            } else {
                px[2]
            };
            let a = px[3];
            bytes.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            bytes.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            bytes.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            bytes.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        levels.push((w, h, bytes));
        if w == 1 && h == 1 {
            break;
        }
        let nw = (w / 2).max(1);
        let nh = (h / 2).max(1);
        // Periodic wrap tent kernel [1, 3, 3, 1] / 8 for 2x downsample
        let mut horiz = vec![[0.0f32; 4]; (nw * h) as usize];
        for y in 0..h {
            let row = (y * w) as usize;
            let drow = (y * nw) as usize;
            for x in 0..nw {
                let x0 = ((2 * x + w - 1) % w) as usize;
                let x1 = ((2 * x) % w) as usize;
                let x2 = ((2 * x + 1) % w) as usize;
                let x3 = ((2 * x + 2) % w) as usize;
                for c in 0..4 {
                    horiz[drow + x as usize][c] = (cur[row + x0][c]
                        + 3.0 * cur[row + x1][c]
                        + 3.0 * cur[row + x2][c]
                        + cur[row + x3][c])
                        * 0.125;
                }
            }
        }
        let mut next = vec![[0.0f32; 4]; (nw * nh) as usize];
        for y in 0..nh {
            let y0 = ((2 * y + h - 1) % h) as usize;
            let y1 = ((2 * y) % h) as usize;
            let y2 = ((2 * y + 1) % h) as usize;
            let y3 = ((2 * y + 2) % h) as usize;
            for x in 0..nw {
                let xi = x as usize;
                for c in 0..4 {
                    next[(y * nw) as usize + xi][c] = (horiz[y0 * nw as usize + xi][c]
                        + 3.0 * horiz[y1 * nw as usize + xi][c]
                        + 3.0 * horiz[y2 * nw as usize + xi][c]
                        + horiz[y3 * nw as usize + xi][c])
                        * 0.125;
                }
            }
        }
        cur = next;
        w = nw;
        h = nh;
    }
    levels
}

pub type MipLevelData = Vec<(u32, u32, Vec<u8>)>;

/// Build normal + ARM mip chains together with Toksvig normal-variance-to-roughness folding.
/// Returns `(normal_mips_rgba, arm_mips_rgba)`.
pub fn build_normal_and_arm_mips_toksvig(
    base_normal_rgba: &[u8],
    base_arm_rgba: Option<&[u8]>,
    width: u32,
    height: u32,
    zero_dielectric_metal: bool,
) -> (MipLevelData, Option<MipLevelData>) {
    let mut n_cur: Vec<[f32; 3]> = base_normal_rgba
        .chunks_exact(4)
        .map(|px| {
            let nx = px[0] as f32 / 127.5 - 1.0;
            let ny = px[1] as f32 / 127.5 - 1.0;
            let nz = (px[2] as f32 / 127.5 - 1.0).max(0.01);
            let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
            [nx / len, ny / len, nz / len]
        })
        .collect();

    let mut arm_cur: Option<Vec<[f32; 3]>> = base_arm_rgba.map(|arm| {
        arm.chunks_exact(4)
            .map(|px| {
                let ao = px[0] as f32 / 255.0;
                let rough = (px[1] as f32 / 255.0).clamp(0.04, 1.0);
                let metal = if zero_dielectric_metal && px[2] < 31 {
                    0.0
                } else {
                    px[2] as f32 / 255.0
                };
                [ao, rough, metal]
            })
            .collect()
    });

    let mut n_levels = Vec::new();
    let mut arm_levels = arm_cur.as_ref().map(|_| Vec::new());

    let mut w = width;
    let mut h = height;

    loop {
        let mut n_bytes = Vec::with_capacity((w * h * 4) as usize);
        let mut toksvig_var = Vec::with_capacity((w * h) as usize);
        for v in &n_cur {
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
                .sqrt()
                .clamp(1e-4, 1.0);
            let nx = v[0] / len;
            let ny = v[1] / len;
            let nz = v[2] / len;
            // Toksvig variance estimate from averaged normal length: sigma^2 = (1 - len) / (2 * len)
            let var = ((1.0 - len) / (2.0 * len.max(0.25))).clamp(0.0, 0.5);
            toksvig_var.push(var);
            n_bytes.push(((nx * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8);
            n_bytes.push(((ny * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8);
            n_bytes.push(((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8);
            n_bytes.push(255);
        }
        n_levels.push((w, h, n_bytes));

        if let (Some(arm_vec), Some(arm_out)) = (&arm_cur, &mut arm_levels) {
            let mut a_bytes = Vec::with_capacity((w * h * 4) as usize);
            for (px, &var) in arm_vec.iter().zip(&toksvig_var) {
                // Fold normal-distribution variance into perceptual roughness
                let r2 = px[1] * px[1] + var;
                let rough = r2.sqrt().clamp(0.04, 1.0);
                a_bytes.push((px[0].clamp(0.0, 1.0) * 255.0).round() as u8);
                a_bytes.push((rough * 255.0).round() as u8);
                a_bytes.push((px[2].clamp(0.0, 1.0) * 255.0).round() as u8);
                a_bytes.push(255);
            }
            arm_out.push((w, h, a_bytes));
        }

        if w == 1 && h == 1 {
            break;
        }
        let nw = (w / 2).max(1);
        let nh = (h / 2).max(1);
        let mut n_next = vec![[0.0f32; 3]; (nw * nh) as usize];
        for y in 0..nh {
            let y0 = (2 * y) % h;
            let y1 = (2 * y + 1) % h;
            for x in 0..nw {
                let x0 = (2 * x) % w;
                let x1 = (2 * x + 1) % w;
                let idx = [
                    (y0 * w + x0) as usize,
                    (y0 * w + x1) as usize,
                    (y1 * w + x0) as usize,
                    (y1 * w + x1) as usize,
                ];
                let mut sum = [0.0f32; 3];
                for i in idx {
                    // Preserve unit length of each source normal before averaging so Toksvig tracks variance
                    let v = n_cur[i];
                    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-5);
                    sum[0] += v[0] / l * 0.25;
                    sum[1] += v[1] / l * 0.25;
                    sum[2] += v[2] / l * 0.25;
                }
                n_next[(y * nw + x) as usize] = sum;
            }
        }
        n_cur = n_next;

        if let Some(arm_vec) = &arm_cur {
            let mut a_next = vec![[0.0f32; 3]; (nw * nh) as usize];
            for y in 0..nh {
                let y0 = (2 * y) % h;
                let y1 = (2 * y + 1) % h;
                for x in 0..nw {
                    let x0 = (2 * x) % w;
                    let x1 = (2 * x + 1) % w;
                    let idx = [
                        (y0 * w + x0) as usize,
                        (y0 * w + x1) as usize,
                        (y1 * w + x0) as usize,
                        (y1 * w + x1) as usize,
                    ];
                    let mut sum = [0.0f32; 3];
                    for i in idx {
                        sum[0] += arm_vec[i][0] * 0.25;
                        // Roughness variance averages in linear variance (r^2)
                        sum[1] += arm_vec[i][1] * arm_vec[i][1] * 0.25;
                        sum[2] += arm_vec[i][2] * 0.25;
                    }
                    sum[1] = sum[1].sqrt();
                    a_next[(y * nw + x) as usize] = sum;
                }
            }
            arm_cur = Some(a_next);
        }

        w = nw;
        h = nh;
    }

    (n_levels, arm_levels)
}

/// Decode an in-memory KTX2 byte slice (RGBA8, BC5_UNORM, BC7_UNORM, BC7_SRGB; Zstd/Zlib/None).
pub fn decode_ktx2_bytes_to_rgba8(raw_file: &[u8], label: &str) -> Result<DecodedKtx2, String> {
    let reader =
        ktx2::Reader::new(raw_file).map_err(|e| format!("failed to parse KTX2 {label}: {e:?}"))?;
    let header = reader.header();
    let vk_format = header.format.map(|f| f.value()).unwrap_or(0);
    let w0 = header.pixel_width;
    let h0 = header.pixel_height.max(1);

    let mut decompressed_levels = Vec::with_capacity(header.level_count as usize);
    for (lvl_idx, level) in reader.levels().enumerate() {
        let bytes = match header.supercompression_scheme {
            None => level.data.to_vec(),
            Some(SupercompressionScheme::Zstandard) => {
                let mut cursor = std::io::Cursor::new(level.data);
                let mut decoder = ruzstd::decoding::StreamingDecoder::new(&mut cursor)
                    .map_err(|e| format!("zstd init error at mip {lvl_idx}: {e}"))?;
                let mut buf = Vec::new();
                decoder
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("zstd decode error at mip {lvl_idx}: {e}"))?;
                buf
            }
            Some(SupercompressionScheme::ZLIB) => {
                let mut decoder = flate2::read::ZlibDecoder::new(level.data);
                let mut buf = Vec::new();
                decoder
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("zlib decode error at mip {lvl_idx}: {e}"))?;
                buf
            }
            Some(other) => {
                return Err(format!(
                    "unsupported KTX2 supercompression scheme {other:?} in {label}"
                ));
            }
        };
        decompressed_levels.push(bytes);
    }

    let mut levels_rgba = Vec::with_capacity(decompressed_levels.len());
    for (lvl_idx, data) in decompressed_levels.iter().enumerate() {
        let mw = (w0 >> lvl_idx).max(1);
        let mh = (h0 >> lvl_idx).max(1);
        let rgba = match header.format {
            Some(Format::R8G8B8A8_UNORM) | Some(Format::R8G8B8A8_SRGB) => {
                let expected = (mw * mh * 4) as usize;
                if data.len() != expected {
                    return Err(format!(
                        "{label}: mip {lvl_idx} RGBA8 byte len {} != {expected}",
                        data.len()
                    ));
                }
                data.clone()
            }
            Some(Format::BC5_UNORM_BLOCK) => decode_bc5_image(data, mw, mh)?,
            Some(Format::BC7_UNORM_BLOCK) | Some(Format::BC7_SRGB_BLOCK) => {
                decode_bc7_image(data, mw, mh)?
            }
            other => {
                return Err(format!(
                    "{label}: unsupported KTX2 format {other:?} for decoding"
                ));
            }
        };
        levels_rgba.push(rgba);
    }

    Ok(DecodedKtx2 {
        vk_format,
        width: w0,
        height: h0,
        levels_rgba,
    })
}

/// Decode a KTX2 file (RGBA8, BC5_UNORM, BC7_UNORM, BC7_SRGB; Zstd/Zlib/None) into RGBA8 mip levels.
pub fn decode_ktx2_to_rgba8(path: &Path) -> Result<DecodedKtx2, String> {
    let raw_file = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    decode_ktx2_bytes_to_rgba8(raw_file.as_slice(), &path.display().to_string())
}

fn decode_bc4_block(block: &[u8]) -> [u8; 16] {
    let e0 = block[0];
    let e1 = block[1];
    let mut palette = [0u8; 8];
    palette[0] = e0;
    palette[1] = e1;
    if e0 > e1 {
        for i in 1..7 {
            palette[i + 1] = (((7 - i) as u32 * e0 as u32 + i as u32 * e1 as u32 + 3) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            palette[i + 1] = (((5 - i) as u32 * e0 as u32 + i as u32 * e1 as u32 + 2) / 5) as u8;
        }
        palette[6] = 0;
        palette[7] = 255;
    }
    let mut bits = 0u64;
    for i in 0..6 {
        bits |= (block[2 + i] as u64) << (8 * i);
    }
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        let idx = ((bits >> (3 * i)) & 0x7) as usize;
        *slot = palette[idx];
    }
    out
}

pub fn decode_bc5_image(blocks: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let bx = w.div_ceil(4) as usize;
    let by = h.div_ceil(4) as usize;
    let expected = bx * by * 16;
    if blocks.len() < expected {
        return Err(format!(
            "BC5 buffer too small: {} < {expected} ({w}x{h})",
            blocks.len()
        ));
    }
    let mut out = vec![0u8; (w * h * 4) as usize];
    for ty in 0..by {
        for tx in 0..bx {
            let off = (ty * bx + tx) * 16;
            let r_vals = decode_bc4_block(&blocks[off..off + 8]);
            let g_vals = decode_bc4_block(&blocks[off + 8..off + 16]);
            for py in 0..4u32 {
                let y = (ty as u32) * 4 + py;
                if y >= h {
                    continue;
                }
                for px in 0..4u32 {
                    let x = (tx as u32) * 4 + px;
                    if x >= w {
                        continue;
                    }
                    let si = (py * 4 + px) as usize;
                    let r = r_vals[si];
                    let g = g_vals[si];
                    let nx = r as f32 / 127.5 - 1.0;
                    let ny = g as f32 / 127.5 - 1.0;
                    let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                    let b = ((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let di = ((y * w + x) * 4) as usize;
                    out[di] = r;
                    out[di + 1] = g;
                    out[di + 2] = b;
                    out[di + 3] = 255;
                }
            }
        }
    }
    Ok(out)
}

// --- Pure-Rust Khronos BPTC (BC7) block decoder (all 8 modes) ---

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    fn read_bits(&mut self, count: usize) -> u32 {
        let mut val = 0u32;
        for i in 0..count {
            let byte_idx = self.bit_pos >> 3;
            let bit_idx = self.bit_pos & 7;
            if byte_idx < self.data.len() {
                let bit = ((self.data[byte_idx] >> bit_idx) & 1) as u32;
                val |= bit << i;
            }
            self.bit_pos += 1;
        }
        val
    }
}

const BC7_PARTITIONS_2: [[u8; 16]; 64] = [
    [0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1],
    [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1],
    [0, 1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1],
    [0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1],
    [0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1, 1],
    [0, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0],
    [0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0],
    [0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0],
    [0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 0, 1],
    [0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0],
    [0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0],
    [0, 0, 1, 1, 0, 1, 1, 0, 0, 1, 1, 0, 1, 1, 0, 0],
    [0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [0, 1, 1, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 1, 0],
    [0, 0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0],
    [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1],
    [0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0],
    [0, 0, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0],
    [0, 1, 0, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 0],
    [0, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1],
    [0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 0, 0, 1, 0, 1],
    [0, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 0],
    [0, 0, 0, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 0, 0, 0],
    [0, 0, 1, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 0, 1, 1, 1, 1, 0, 1, 1, 1, 0, 0],
    [0, 1, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 1, 1, 0],
    [0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1],
    [0, 1, 1, 0, 0, 1, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1],
    [0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0],
    [0, 0, 0, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0],
    [0, 1, 1, 0, 1, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0, 0, 1, 0, 0, 1],
    [0, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 0],
    [0, 1, 1, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 1],
    [0, 1, 1, 0, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1],
    [0, 1, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1],
    [0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1, 1, 1, 0],
    [0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1],
];

const BC7_PARTITIONS_3: [[u8; 16]; 64] = [
    [0, 0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 1, 2, 2, 2, 2],
    [0, 0, 0, 1, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 2, 1],
    [0, 0, 0, 0, 2, 0, 0, 1, 2, 2, 1, 1, 2, 2, 1, 1],
    [0, 2, 2, 2, 0, 0, 2, 2, 0, 0, 1, 1, 0, 1, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2],
    [0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 2, 2, 0, 0, 2, 2],
    [0, 0, 2, 2, 0, 0, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 0, 1, 1, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2],
    [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2],
    [0, 1, 1, 2, 0, 1, 1, 2, 0, 1, 1, 2, 0, 1, 1, 2],
    [0, 1, 2, 2, 0, 1, 2, 2, 0, 1, 2, 2, 0, 1, 2, 2],
    [0, 0, 1, 1, 0, 1, 1, 2, 1, 1, 2, 2, 1, 2, 2, 2],
    [0, 0, 1, 1, 2, 0, 0, 1, 2, 2, 0, 0, 2, 2, 2, 0],
    [0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 1, 2, 1, 1, 2, 2],
    [0, 1, 1, 1, 0, 0, 1, 1, 2, 0, 0, 1, 2, 2, 0, 0],
    [0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1, 2, 2],
    [0, 0, 2, 2, 0, 0, 2, 2, 0, 0, 2, 2, 1, 1, 1, 1],
    [0, 1, 1, 1, 0, 1, 1, 1, 0, 2, 2, 2, 0, 2, 2, 2],
    [0, 0, 0, 1, 0, 0, 0, 1, 2, 2, 2, 1, 2, 2, 2, 1],
    [0, 0, 0, 0, 0, 0, 1, 1, 0, 1, 2, 2, 0, 1, 2, 2],
    [0, 0, 0, 0, 1, 1, 0, 0, 2, 2, 1, 0, 2, 2, 1, 0],
    [0, 1, 2, 2, 0, 1, 2, 2, 0, 0, 1, 1, 0, 0, 0, 0],
    [0, 0, 1, 2, 0, 0, 1, 2, 1, 1, 2, 2, 2, 2, 2, 2],
    [0, 1, 1, 0, 1, 2, 2, 1, 1, 2, 2, 1, 0, 1, 1, 0],
    [0, 0, 0, 0, 0, 1, 1, 0, 1, 2, 2, 1, 1, 2, 2, 1],
    [0, 0, 2, 2, 1, 1, 0, 2, 1, 1, 0, 2, 0, 0, 2, 2],
    [0, 1, 1, 0, 0, 1, 1, 0, 2, 0, 0, 2, 2, 2, 2, 2],
    [0, 0, 1, 1, 0, 1, 2, 2, 0, 1, 2, 2, 0, 0, 1, 1],
    [0, 0, 0, 0, 2, 0, 0, 0, 2, 2, 1, 1, 2, 2, 2, 1],
    [0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 2, 2, 2],
    [0, 2, 2, 2, 0, 0, 2, 2, 0, 0, 1, 2, 0, 0, 1, 1],
    [0, 0, 1, 1, 0, 0, 1, 2, 0, 0, 2, 2, 0, 2, 2, 2],
    [0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2, 0],
    [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 0, 0, 0, 0],
    [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0],
    [0, 1, 2, 0, 2, 0, 1, 2, 1, 2, 0, 1, 0, 1, 2, 0],
    [0, 0, 1, 1, 2, 2, 0, 0, 1, 1, 2, 2, 0, 0, 1, 1],
    [0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 0, 0, 0, 0, 1, 1],
    [0, 1, 0, 1, 0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 2, 1, 2, 1, 2, 1],
    [0, 0, 2, 2, 1, 1, 2, 2, 0, 0, 2, 2, 1, 1, 2, 2],
    [0, 0, 2, 2, 0, 0, 1, 1, 0, 0, 2, 2, 0, 0, 1, 1],
    [0, 2, 2, 0, 1, 2, 2, 1, 0, 2, 2, 0, 1, 2, 2, 1],
    [0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 0, 1, 0, 1],
    [0, 0, 0, 0, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1],
    [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 2, 2, 2],
    [0, 2, 2, 2, 0, 1, 1, 1, 0, 2, 2, 2, 0, 1, 1, 1],
    [0, 0, 0, 2, 1, 1, 1, 2, 0, 0, 0, 2, 1, 1, 1, 2],
    [0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1, 2],
    [0, 2, 2, 2, 0, 1, 1, 1, 0, 1, 1, 1, 0, 2, 2, 2],
    [0, 0, 0, 2, 1, 1, 1, 2, 1, 1, 1, 2, 0, 0, 0, 2],
    [0, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 2, 2],
    [0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 2, 1, 1, 2],
    [0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 0, 2, 2, 0, 0, 1, 1, 0, 0, 1, 1, 0, 0, 2, 2],
    [0, 0, 2, 2, 1, 1, 2, 2, 1, 1, 2, 2, 0, 0, 2, 2],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 1, 2],
    [0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1],
    [0, 2, 2, 2, 1, 2, 2, 2, 0, 2, 2, 2, 1, 2, 2, 2],
    [0, 1, 0, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2],
    [0, 1, 1, 1, 2, 0, 1, 1, 2, 2, 0, 1, 2, 2, 2, 0],
];

const BC7_ANCHOR_2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8,
    2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2,
    2, 15, 15, 15, 15, 15, 2, 2, 15,
];

const BC7_ANCHOR_3A: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5,
    15, 15, 8, 13, 8, 3, 3, 3, 3, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15, 15,
    15, 15, 15, 2, 2, 2, 2,
];

const BC7_ANCHOR_3B: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6,
    10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15,
    15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

const WEIGHTS2: [u16; 4] = [0, 21, 43, 64];
const WEIGHTS3: [u16; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const WEIGHTS4: [u16; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

fn unquantize_bc7(val: u32, bits: usize) -> u8 {
    let shifted = val << (8 - bits);
    (shifted | (shifted >> bits)) as u8
}

fn interp_bc7(e0: u8, e1: u8, weight: u16) -> u8 {
    (((64 - weight) * e0 as u16 + weight * e1 as u16 + 32) >> 6) as u8
}

fn decode_bc7_block(block: &[u8]) -> [[u8; 4]; 16] {
    let mut br = BitReader::new(block);
    let mut mode = 0usize;
    while mode < 8 && br.read_bits(1) == 0 {
        mode += 1;
    }
    if mode >= 8 {
        return [[0, 0, 0, 255]; 16];
    }

    // (ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2)
    let (ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2): (
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
    ) = match mode {
        0 => (3, 4, 0, 0, 4, 0, 1, 0, 3, 0),
        1 => (2, 6, 0, 0, 6, 0, 0, 1, 3, 0),
        2 => (3, 6, 0, 0, 5, 0, 0, 0, 2, 0),
        3 => (2, 6, 0, 0, 7, 0, 1, 0, 2, 0),
        4 => (1, 0, 2, 1, 5, 6, 0, 0, 2, 3),
        5 => (1, 0, 2, 0, 7, 8, 0, 0, 2, 2),
        6 => (1, 0, 0, 0, 7, 7, 1, 0, 4, 0),
        _ => (2, 6, 0, 0, 5, 5, 1, 0, 2, 0),
    };

    let part = if pb > 0 { br.read_bits(pb) as usize } else { 0 };
    let rotation = if rb > 0 { br.read_bits(rb) as usize } else { 0 };
    let idx_mode = if isb > 0 {
        br.read_bits(isb) as usize
    } else {
        0
    };

    let num_ep = ns * 2;
    let mut ep = [[0u32; 4]; 6];
    for c in 0..3 {
        for slot in ep.iter_mut().take(num_ep) {
            slot[c] = br.read_bits(cb);
        }
    }
    if ab > 0 {
        for slot in ep.iter_mut().take(num_ep) {
            slot[3] = br.read_bits(ab);
        }
    }
    let mut pbits = [0u32; 6];
    if epb > 0 {
        for slot in pbits.iter_mut().take(num_ep) {
            *slot = br.read_bits(1);
        }
    } else if spb > 0 {
        let p0 = br.read_bits(1);
        let p1 = br.read_bits(1);
        pbits[0] = p0;
        pbits[1] = p0;
        pbits[2] = p1;
        pbits[3] = p1;
    }

    let c_total = cb + epb + spb;
    let a_total = if ab > 0 { ab + epb + spb } else { 0 };
    let mut ep_u8 = [[255u8; 4]; 6];
    for e in 0..num_ep {
        for c in 0..3 {
            let v = if epb + spb > 0 {
                (ep[e][c] << 1) | pbits[e]
            } else {
                ep[e][c]
            };
            ep_u8[e][c] = unquantize_bc7(v, c_total);
        }
        if ab > 0 {
            let v = if epb + spb > 0 {
                (ep[e][3] << 1) | pbits[e]
            } else {
                ep[e][3]
            };
            ep_u8[e][3] = unquantize_bc7(v, a_total);
        }
    }

    let mut subset_of = [0usize; 16];
    let mut is_anchor = [false; 16];
    is_anchor[0] = true;
    if ns == 2 {
        for i in 0..16 {
            subset_of[i] = BC7_PARTITIONS_2[part][i] as usize;
        }
        is_anchor[BC7_ANCHOR_2[part] as usize] = true;
    } else if ns == 3 {
        for i in 0..16 {
            subset_of[i] = BC7_PARTITIONS_3[part][i] as usize;
        }
        is_anchor[BC7_ANCHOR_3A[part] as usize] = true;
        is_anchor[BC7_ANCHOR_3B[part] as usize] = true;
    }

    let mut color_idx = [0usize; 16];
    for i in 0..16 {
        let bits = if is_anchor[i] { ib - 1 } else { ib };
        color_idx[i] = br.read_bits(bits) as usize;
    }
    let mut alpha_idx = [0usize; 16];
    if ib2 > 0 {
        for (i, slot) in alpha_idx.iter_mut().enumerate() {
            let bits = if i == 0 { ib2 - 1 } else { ib2 };
            *slot = br.read_bits(bits) as usize;
        }
    }

    let w_for = |bits: usize, idx: usize| -> u16 {
        match bits {
            2 => WEIGHTS2[idx & 3],
            3 => WEIGHTS3[idx & 7],
            _ => WEIGHTS4[idx & 15],
        }
    };

    let mut out = [[0u8; 4]; 16];
    for i in 0..16 {
        let s = subset_of[i];
        let e0 = &ep_u8[s * 2];
        let e1 = &ep_u8[s * 2 + 1];
        let (cw, aw) = if ib2 > 0 {
            if idx_mode == 1 {
                (w_for(ib2, alpha_idx[i]), w_for(ib, color_idx[i]))
            } else {
                (w_for(ib, color_idx[i]), w_for(ib2, alpha_idx[i]))
            }
        } else {
            let w = w_for(ib, color_idx[i]);
            (w, w)
        };
        let mut px = [
            interp_bc7(e0[0], e1[0], cw),
            interp_bc7(e0[1], e1[1], cw),
            interp_bc7(e0[2], e1[2], cw),
            if ab > 0 {
                interp_bc7(e0[3], e1[3], aw)
            } else {
                255
            },
        ];
        match rotation {
            1 => px.swap(0, 3),
            2 => px.swap(1, 3),
            3 => px.swap(2, 3),
            _ => {}
        }
        out[i] = px;
    }
    out
}

pub fn decode_bc7_image(blocks: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let bx = w.div_ceil(4) as usize;
    let by = h.div_ceil(4) as usize;
    let expected = bx * by * 16;
    if blocks.len() < expected {
        return Err(format!(
            "BC7 buffer too small: {} < {expected} ({w}x{h})",
            blocks.len()
        ));
    }
    let mut out = vec![0u8; (w * h * 4) as usize];
    for ty in 0..by {
        for tx in 0..bx {
            let off = (ty * bx + tx) * 16;
            let pixels = decode_bc7_block(&blocks[off..off + 16]);
            for py in 0..4u32 {
                let y = (ty as u32) * 4 + py;
                if y >= h {
                    continue;
                }
                for px in 0..4u32 {
                    let x = (tx as u32) * 4 + px;
                    if x >= w {
                        continue;
                    }
                    let di = ((y * w + x) * 4) as usize;
                    out[di..di + 4].copy_from_slice(&pixels[(py * 4 + px) as usize]);
                }
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct RawMipsJob {
    pub format: TargetFormat,
    pub width: u32,
    pub height: u32,
    pub raw_mips_path: PathBuf,
    pub output_ktx2: PathBuf,
    #[serde(default = "default_true")]
    pub preserve_alpha: bool,
    #[serde(default)]
    pub fast: bool,
    #[serde(default = "default_writer")]
    pub writer: String,
}

fn default_true() -> bool {
    true
}

fn default_writer() -> String {
    "Survival Lab art_baker".to_string()
}

#[derive(Debug, Deserialize)]
pub struct RawMipsManifest {
    pub jobs: Vec<RawMipsJob>,
}

/// Read packed raw RGBA8 mip chain file (`[mip0_rgba, mip1_rgba, ..., 1x1_rgba]` concatenated)
/// and compress every level to BC7/BC5, writing an uncompressed KTX2 ready for optional Zstd pass.
pub fn run_raw_mips_manifest(manifest_path: &Path) -> Result<usize, String> {
    let text = fs::read_to_string(manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
    let manifest: RawMipsManifest = serde_json::from_str(&text)
        .map_err(|e| format!("invalid raw-mips manifest {}: {e}", manifest_path.display()))?;

    manifest
        .jobs
        .par_iter()
        .try_for_each(|job| -> Result<(), String> {
            let raw = fs::read(&job.raw_mips_path)
                .map_err(|e| format!("failed to read {}: {e}", job.raw_mips_path.display()))?;
            let mut offset = 0usize;
            let mut w = job.width;
            let mut h = job.height;
            let mut level_slices: Vec<(u32, u32, &[u8])> = Vec::new();
            loop {
                let byte_len = (w * h * 4) as usize;
                let end = offset + byte_len;
                if end > raw.len() {
                    return Err(format!(
                        "{}: raw mip buffer truncated at {w}x{h} (need {end}, have {})",
                        job.raw_mips_path.display(),
                        raw.len()
                    ));
                }
                level_slices.push((w, h, &raw[offset..end]));
                offset = end;
                if w == 1 && h == 1 {
                    break;
                }
                w = (w / 2).max(1);
                h = (h / 2).max(1);
            }
            if offset != raw.len() {
                return Err(format!(
                    "{}: trailing {} bytes after 1x1 mip",
                    job.raw_mips_path.display(),
                    raw.len() - offset
                ));
            }

            let levels_blocks: Vec<Vec<u8>> = level_slices
                .par_iter()
                .map(|&(mw, mh, slice)| match job.format {
                    TargetFormat::Bc7Srgb | TargetFormat::Bc7Unorm => {
                        compress_mip_bc7(slice, mw, mh, job.preserve_alpha, job.fast)
                    }
                    TargetFormat::Bc5Unorm => compress_mip_bc5(slice, mw, mh),
                })
                .collect();

            write_ktx2_blocks(
                &job.output_ktx2,
                job.format.vk_format(),
                job.width,
                job.height,
                &levels_blocks,
                &job.writer,
            )
        })?;

    Ok(manifest.jobs.len())
}

pub fn encode_single_png(
    input_png: &Path,
    output_ktx2: &Path,
    format: TargetFormat,
    preserve_alpha: bool,
    fast: bool,
    zero_dielectric_metal: bool,
) -> Result<(u32, u32, usize), String> {
    let img = image::open(input_png)
        .map_err(|e| format!("failed to open {}: {e}", input_png.display()))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let mut raw = img.into_raw();
    if zero_dielectric_metal {
        for px in raw.chunks_exact_mut(4) {
            if px[2] < 31 {
                px[2] = 0;
            }
        }
    }
    let mips = match format {
        TargetFormat::Bc5Unorm => build_normal_and_arm_mips_toksvig(&raw, None, w, h, false).0,
        TargetFormat::Bc7Srgb => build_rgba_mips(&raw, w, h, true),
        TargetFormat::Bc7Unorm => build_rgba_mips(&raw, w, h, false),
    };
    let blocks: Vec<Vec<u8>> = mips
        .par_iter()
        .map(|(mw, mh, slice)| match format {
            TargetFormat::Bc7Srgb | TargetFormat::Bc7Unorm => {
                compress_mip_bc7(slice, *mw, *mh, preserve_alpha, fast)
            }
            TargetFormat::Bc5Unorm => compress_mip_bc5(slice, *mw, *mh),
        })
        .collect();
    let count = blocks.len();
    write_ktx2_blocks(
        output_ktx2,
        format.vk_format(),
        w,
        h,
        &blocks,
        "Survival Lab art_baker",
    )?;
    Ok((w, h, count))
}

/// Encoded in-memory procedural BC7/BC5 KTX2 PBR triplet with exact raw baseline byte counts.
#[derive(Debug, Clone)]
pub struct EncodedPbrTriplet {
    pub width: u32,
    pub height: u32,
    pub mip_count: usize,
    /// `BC7_SRGB_BLOCK` KTX2 (`RGB` = sRGB diffuse albedo, `A` = normalized heightfield).
    pub diffuse_height_ktx2: Vec<u8>,
    /// `BC5_UNORM_BLOCK` KTX2 (`RG` = OpenGL `+Y`-up tangent-space normal).
    pub normal_gl_ktx2: Vec<u8>,
    /// `BC7_UNORM_BLOCK` KTX2 (`R` = AO, `G` = Toksvig-folded roughness, `B` = metallic).
    pub arm_toksvig_ktx2: Vec<u8>,
    /// Total byte size of the 3 un-supercompressed (`supercompressionScheme = None`) BC7/BC5 KTX2 files.
    pub raw_bcn_ktx2_bytes: usize,
    /// Total byte size of the 3 uncompressed `R8G8B8A8` full-mipchain KTX2 files.
    pub raw_rgba8_ktx2_bytes: usize,
}

/// Build full linear/Toksvig mip chains and encode a procedural PBR BC7/BC5 KTX2 triplet in memory.
#[allow(clippy::too_many_arguments)]
pub fn encode_procedural_pbr_triplet_ktx2(
    diffuse_height_rgba: &[u8],
    normal_gl_rgba: &[u8],
    arm_rgba: &[u8],
    width: u32,
    height: u32,
    zero_dielectric_metal: bool,
    fast_bc7: bool,
    zlib_supercompress: bool,
) -> Result<EncodedPbrTriplet, String> {
    let expected = (width * height * 4) as usize;
    if diffuse_height_rgba.len() != expected
        || normal_gl_rgba.len() != expected
        || arm_rgba.len() != expected
    {
        return Err(format!(
            "PBR triplet input buffer mismatch for {width}x{height} (expected {expected} bytes/map)"
        ));
    }

    let diffuse_mips = build_rgba_mips(diffuse_height_rgba, width, height, true);
    let (normal_mips, arm_mips_opt) = build_normal_and_arm_mips_toksvig(
        normal_gl_rgba,
        Some(arm_rgba),
        width,
        height,
        zero_dielectric_metal,
    );
    let arm_mips =
        arm_mips_opt.ok_or_else(|| "ARM mip chain missing from Toksvig builder".to_string())?;
    let mip_count = diffuse_mips.len();

    let diffuse_rgba_payloads: Vec<Vec<u8>> =
        diffuse_mips.iter().map(|(_, _, d)| d.clone()).collect();
    let normal_rgba_payloads: Vec<Vec<u8>> =
        normal_mips.iter().map(|(_, _, d)| d.clone()).collect();
    let arm_rgba_payloads: Vec<Vec<u8>> = arm_mips.iter().map(|(_, _, d)| d.clone()).collect();

    let raw_rgba8_diffuse = encode_ktx2_blocks_to_vec(
        Format::R8G8B8A8_SRGB,
        width,
        height,
        &diffuse_rgba_payloads,
        "Survival Lab art_baker",
        false,
    )?;
    let raw_rgba8_normal = encode_ktx2_blocks_to_vec(
        Format::R8G8B8A8_UNORM,
        width,
        height,
        &normal_rgba_payloads,
        "Survival Lab art_baker",
        false,
    )?;
    let raw_rgba8_arm = encode_ktx2_blocks_to_vec(
        Format::R8G8B8A8_UNORM,
        width,
        height,
        &arm_rgba_payloads,
        "Survival Lab art_baker",
        false,
    )?;
    let raw_rgba8_ktx2_bytes =
        raw_rgba8_diffuse.len() + raw_rgba8_normal.len() + raw_rgba8_arm.len();

    let diffuse_blocks: Vec<Vec<u8>> = diffuse_mips
        .par_iter()
        .map(|(mw, mh, data)| compress_mip_bc7(data, *mw, *mh, true, fast_bc7))
        .collect();
    let normal_blocks: Vec<Vec<u8>> = normal_mips
        .par_iter()
        .map(|(mw, mh, data)| compress_mip_bc5(data, *mw, *mh))
        .collect();
    let arm_blocks: Vec<Vec<u8>> = arm_mips
        .par_iter()
        .map(|(mw, mh, data)| compress_mip_bc7(data, *mw, *mh, false, fast_bc7))
        .collect();

    let raw_bcn_diffuse = encode_ktx2_blocks_to_vec(
        Format::BC7_SRGB_BLOCK,
        width,
        height,
        &diffuse_blocks,
        "Survival Lab art_baker",
        false,
    )?;
    let raw_bcn_normal = encode_ktx2_blocks_to_vec(
        Format::BC5_UNORM_BLOCK,
        width,
        height,
        &normal_blocks,
        "Survival Lab art_baker",
        false,
    )?;
    let raw_bcn_arm = encode_ktx2_blocks_to_vec(
        Format::BC7_UNORM_BLOCK,
        width,
        height,
        &arm_blocks,
        "Survival Lab art_baker",
        false,
    )?;
    let raw_bcn_ktx2_bytes = raw_bcn_diffuse.len() + raw_bcn_normal.len() + raw_bcn_arm.len();

    let (diffuse_height_ktx2, normal_gl_ktx2, arm_toksvig_ktx2) = if zlib_supercompress {
        (
            encode_ktx2_blocks_to_vec(
                Format::BC7_SRGB_BLOCK,
                width,
                height,
                &diffuse_blocks,
                "Survival Lab art_baker",
                true,
            )?,
            encode_ktx2_blocks_to_vec(
                Format::BC5_UNORM_BLOCK,
                width,
                height,
                &normal_blocks,
                "Survival Lab art_baker",
                true,
            )?,
            encode_ktx2_blocks_to_vec(
                Format::BC7_UNORM_BLOCK,
                width,
                height,
                &arm_blocks,
                "Survival Lab art_baker",
                true,
            )?,
        )
    } else {
        (raw_bcn_diffuse, raw_bcn_normal, raw_bcn_arm)
    };

    Ok(EncodedPbrTriplet {
        width,
        height,
        mip_count,
        diffuse_height_ktx2,
        normal_gl_ktx2,
        arm_toksvig_ktx2,
        raw_bcn_ktx2_bytes,
        raw_rgba8_ktx2_bytes,
    })
}
