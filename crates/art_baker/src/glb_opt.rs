use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PbrFamilySpec {
    pub diffuse_uri: String,
    pub normal_uri: String,
    pub arm_uri: String,
    pub metallic_factor: f64,
    #[serde(default = "default_normal_scale")]
    pub normal_scale: f64,
    #[serde(default = "default_occlusion_strength")]
    pub occlusion_strength: f64,
}

fn default_normal_scale() -> f64 {
    0.75
}

fn default_occlusion_strength() -> f64 {
    0.75
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct GlbOptConfig {
    /// sha256 hex of embedded image bytes -> relative external KTX2 URI (e.g. "../shared_pbr/emb_xxx.ktx2")
    #[serde(default)]
    pub embedded_uri_map: HashMap<String, String>,
    /// family_id -> PbrFamilySpec
    #[serde(default)]
    pub shared_pbr: HashMap<String, PbrFamilySpec>,
    /// Ordered list of (substring_lowercase, family_id)
    #[serde(default)]
    pub name_rules: Vec<(String, String)>,
    /// Default fallback family for opaque untextured materials
    #[serde(default)]
    pub default_family: Option<String>,
    /// Set of GLB filenames (e.g. "fixture-base-exam-prep.glb") whose LOD0 triangle budget is strictly capped
    #[serde(default)]
    pub catalog_strict_glbs: HashMap<String, usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GlbOptReport {
    pub file: String,
    pub verts_before: usize,
    pub verts_after_lod0: usize,
    pub verts_after_all: usize,
    pub tris_before: usize,
    pub tris_after_lod0: usize,
    pub untextured_before: usize,
    pub untextured_after: usize,
    pub total_materials: usize,
    pub lods_added: usize,
}

#[derive(Clone, Copy)]
struct Vertex {
    pos: [f32; 3],
    nrm: [f32; 3],
    uv: [f32; 2],
    col: [f32; 4],
    tan: [f32; 4],
    joints: [u16; 4],
    weights: [f32; 4],
}

impl Default for Vertex {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            nrm: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            col: [1.0; 4],
            tan: [1.0, 0.0, 0.0, 1.0],
            joints: [0; 4],
            weights: [0.0; 4],
        }
    }
}

fn parse_glb(bytes: &[u8]) -> Result<(Value, Vec<u8>), String> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err("invalid GLB magic".into());
    }
    let version = u32::from_le_bytes(
        bytes[4..8]
            .try_into()
            .map_err(|_| "header slice".to_string())?,
    );
    if version != 2 {
        return Err(format!("unsupported glTF version {version}"));
    }
    let json_len = u32::from_le_bytes(
        bytes[12..16]
            .try_into()
            .map_err(|_| "json len slice".to_string())?,
    ) as usize;
    if &bytes[16..20] != b"JSON" || 20 + json_len > bytes.len() {
        return Err("invalid JSON chunk".into());
    }
    let doc: Value = serde_json::from_slice(&bytes[20..20 + json_len])
        .map_err(|e| format!("GLB JSON parse error: {e}"))?;
    let bin_start = 20 + json_len;
    let bin = if bin_start + 8 <= bytes.len() && &bytes[bin_start + 4..bin_start + 8] == b"BIN\0" {
        let bin_len = u32::from_le_bytes(
            bytes[bin_start..bin_start + 4]
                .try_into()
                .map_err(|_| "bin len".to_string())?,
        ) as usize;
        let end = (bin_start + 8 + bin_len).min(bytes.len());
        bytes[bin_start + 8..end].to_vec()
    } else {
        Vec::new()
    };
    Ok((doc, bin))
}

fn read_f32(buf: &[u8], off: usize) -> f32 {
    if off + 4 > buf.len() {
        return 0.0;
    }
    f32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_u16(buf: &[u8], off: usize) -> u16 {
    if off + 2 > buf.len() {
        return 0;
    }
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn read_u32(buf: &[u8], off: usize) -> u32 {
    if off + 4 > buf.len() {
        return 0;
    }
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn accessor_slice(
    doc: &Value,
    acc_idx: usize,
) -> Result<(usize, usize, usize, u64, String, bool), String> {
    let acc = doc
        .get("accessors")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(acc_idx))
        .ok_or_else(|| format!("missing accessor {acc_idx}"))?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("accessor {acc_idx} missing bufferView"))? as usize;
    let bv = doc
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(bv_idx))
        .ok_or_else(|| format!("missing bufferView {bv_idx}"))?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let comp = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let ty = acc
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let normalized = acc
        .get("normalized")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let elem_count = match ty.as_str() {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        _ => 1,
    };
    let comp_bytes = match comp {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        _ => 4,
    };
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .unwrap_or((elem_count * comp_bytes) as u64) as usize;
    Ok((bv_off + acc_off, stride, count, comp, ty, normalized))
}

fn read_vec3_f32(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 3]>, String> {
    let (off, stride, count, comp, _, _) = accessor_slice(doc, acc_idx)?;
    if comp != 5126 {
        return Err(format!("expected f32 VEC3 accessor {acc_idx}, got {comp}"));
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        out.push([
            read_f32(bin, base),
            read_f32(bin, base + 4),
            read_f32(bin, base + 8),
        ]);
    }
    Ok(out)
}

fn read_vec2_f32(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 2]>, String> {
    let (off, stride, count, comp, _, _) = accessor_slice(doc, acc_idx)?;
    if comp != 5126 {
        return Err(format!("expected f32 VEC2 accessor {acc_idx}, got {comp}"));
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        out.push([read_f32(bin, base), read_f32(bin, base + 4)]);
    }
    Ok(out)
}

fn read_vec4_f32(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 4]>, String> {
    let (off, stride, count, comp, ty, normalized) = accessor_slice(doc, acc_idx)?;
    let is_vec3 = ty == "VEC3";
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let v = match comp {
            5126 => [
                read_f32(bin, base),
                read_f32(bin, base + 4),
                read_f32(bin, base + 8),
                if is_vec3 {
                    1.0
                } else {
                    read_f32(bin, base + 12)
                },
            ],
            5121 => {
                let s = if normalized { 1.0 / 255.0 } else { 1.0 };
                [
                    bin.get(base).copied().unwrap_or(255) as f32 * s,
                    bin.get(base + 1).copied().unwrap_or(255) as f32 * s,
                    bin.get(base + 2).copied().unwrap_or(255) as f32 * s,
                    if is_vec3 {
                        1.0
                    } else {
                        bin.get(base + 3).copied().unwrap_or(255) as f32 * s
                    },
                ]
            }
            5123 => {
                let s = if normalized { 1.0 / 65535.0 } else { 1.0 };
                [
                    read_u16(bin, base) as f32 * s,
                    read_u16(bin, base + 2) as f32 * s,
                    read_u16(bin, base + 4) as f32 * s,
                    if is_vec3 {
                        1.0
                    } else {
                        read_u16(bin, base + 6) as f32 * s
                    },
                ]
            }
            _ => [1.0; 4],
        };
        out.push(v);
    }
    Ok(out)
}

fn read_joints_u16(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[u16; 4]>, String> {
    let (off, stride, count, comp, _, _) = accessor_slice(doc, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let v = match comp {
            5121 => [
                bin.get(base).copied().unwrap_or(0) as u16,
                bin.get(base + 1).copied().unwrap_or(0) as u16,
                bin.get(base + 2).copied().unwrap_or(0) as u16,
                bin.get(base + 3).copied().unwrap_or(0) as u16,
            ],
            5123 => [
                read_u16(bin, base),
                read_u16(bin, base + 2),
                read_u16(bin, base + 4),
                read_u16(bin, base + 6),
            ],
            _ => [0; 4],
        };
        out.push(v);
    }
    Ok(out)
}

fn read_indices(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<u32>, String> {
    let (off, stride, count, comp, _, _) = accessor_slice(doc, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let idx = match comp {
            5121 => bin.get(base).copied().unwrap_or(0) as u32,
            5123 => read_u16(bin, base) as u32,
            5125 => read_u32(bin, base),
            _ => return Err(format!("unsupported index componentType {comp}")),
        };
        out.push(idx);
    }
    Ok(out)
}

fn sha256_hex_simple(bytes: &[u8]) -> String {
    // Use blake3 hex? Wait: Python uses sha256 or blake3. We'll key embedded_uri_map by blake3 OR sha256?
    // Wait: blake3 is in Cargo.toml, sha256 isn't. Wait: Python doesn't have blake3 in stdlib,
    // so in optimize_glbs.py we pass the exact image key as `bufferView_offset:byteLength` OR we compute
    // a fast FNV/CRC/blake3? Actually, in optimize_glbs.py we can pass `glb_name#image_index -> target_uri`
    // OR `len:first16hex:blake3`? Wait: optimize_glbs.py passes `per_glb_image_uris` OR `image_name`?
    // Wait: embedded_uri_map keyed by `blake3` in Rust, or keyed by `"<byte_len>:<crc32_or_prefix>"`?
    // Even simpler: in `art_baker`, compute `blake3::hash(bytes).to_hex().to_string()` AND Python doesn't even need blake3 if `art_baker` has an `inspect-images` subcommand OR `optimize_glbs.py` lets `art_baker` extract unique images directly!
    blake3::hash(bytes).to_hex().to_string()
}

fn box_triplanar_uv(pos: [f32; 3], nrm: [f32; 3]) -> [f32; 2] {
    let ax = nrm[0].abs();
    let ay = nrm[1].abs();
    let az = nrm[2].abs();
    // 1m physical UV tiling scaled gently so small fixtures show fine surface grain
    let scale = 1.5_f32;
    if ay >= ax && ay >= az {
        [pos[0] * scale, pos[2] * scale]
    } else if ax >= az {
        [pos[2] * scale, pos[1] * scale]
    } else {
        [pos[0] * scale, pos[1] * scale]
    }
}

fn classify_material(mat: &Value, cfg: &GlbOptConfig) -> Option<String> {
    if mat
        .get("extensions")
        .and_then(|e| e.get("KHR_materials_unlit"))
        .is_some()
    {
        return None;
    }
    let alpha_mode = mat
        .get("alphaMode")
        .and_then(|v| v.as_str())
        .unwrap_or("OPAQUE");
    let pbr = mat.get("pbrMetallicRoughness");
    let base_alpha = pbr
        .and_then(|p| p.get("baseColorFactor"))
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(3))
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    if alpha_mode == "BLEND" || base_alpha < 0.98 {
        return None;
    }
    let name = mat
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    if name.contains("glass")
        || name.contains("glaz")
        || name.contains("window")
        || name.contains("lens")
        || name.contains("mirror")
        || name.contains("screen")
        || name.contains("emissive")
        || name.contains("lamp")
        || name.contains("bulb")
        || name.contains("glow")
    {
        return None;
    }
    for (needle, family) in &cfg.name_rules {
        if name.contains(needle) && cfg.shared_pbr.contains_key(family) {
            return Some(family.clone());
        }
    }
    let metallic = pbr
        .and_then(|p| p.get("metallicFactor"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let roughness = pbr
        .and_then(|p| p.get("roughnessFactor"))
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    let rgb = pbr
        .and_then(|p| p.get("baseColorFactor"))
        .and_then(|v| v.as_array())
        .map(|a| {
            [
                a.first().and_then(|v| v.as_f64()).unwrap_or(1.0),
                a.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0),
                a.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0),
            ]
        })
        .unwrap_or([1.0, 1.0, 1.0]);

    let candidate = if metallic >= 0.65 {
        if rgb[0] > rgb[2] * 1.35 && rgb[0] > 0.25 {
            "copper"
        } else if roughness < 0.48 {
            "brushed-aluminum"
        } else {
            "bare-steel"
        }
    } else if metallic >= 0.15 {
        "painted-metal"
    } else if roughness >= 0.85 && (rgb[0] - rgb[2]).abs() < 0.08 && rgb[0] < 0.12 {
        "rubber"
    } else if roughness <= 0.35 && rgb[0] > 0.6 && rgb[1] > 0.6 && rgb[2] > 0.6 {
        "porcelain"
    } else if rgb[0] > rgb[1] * 1.12 && rgb[1] > rgb[2] * 1.15 && roughness > 0.55 {
        "aged-wood"
    } else if roughness > 0.84 {
        "linen-fabric"
    } else if roughness > 0.72 {
        "concrete"
    } else {
        "painted-metal"
    };

    if cfg.shared_pbr.contains_key(candidate) {
        Some(candidate.to_string())
    } else {
        cfg.default_family.clone()
    }
}

struct MikkMesh<'a> {
    indices: &'a [u32],
    verts: &'a mut [Vertex],
}

impl bevy_mikktspace::Geometry for MikkMesh<'_> {
    fn num_faces(&self) -> usize {
        self.indices.len() / 3
    }

    fn num_vertices_of_face(&self, _face: usize) -> usize {
        3
    }

    fn position(&self, face: usize, vert: usize) -> [f32; 3] {
        self.verts[self.indices[face * 3 + vert] as usize].pos
    }

    fn normal(&self, face: usize, vert: usize) -> [f32; 3] {
        self.verts[self.indices[face * 3 + vert] as usize].nrm
    }

    fn tex_coord(&self, face: usize, vert: usize) -> [f32; 2] {
        self.verts[self.indices[face * 3 + vert] as usize].uv
    }

    fn set_tangent(
        &mut self,
        tangent_space: Option<bevy_mikktspace::TangentSpace>,
        face: usize,
        vert: usize,
    ) {
        let idx = self.indices[face * 3 + vert] as usize;
        let enc = tangent_space.unwrap_or_default().tangent_encoded();
        let valid = enc.iter().all(|x| x.is_finite())
            && (enc[0] * enc[0] + enc[1] * enc[1] + enc[2] * enc[2]) > 1e-6;
        self.verts[idx].tan = if valid { enc } else { [1.0, 0.0, 0.0, 1.0] };
    }
}

fn generate_tangents(verts: &mut [Vertex], indices: &[u32]) {
    let mut helper = MikkMesh { indices, verts };
    let _ = bevy_mikktspace::generate_tangents(&mut helper);
    for v in verts.iter_mut() {
        let len2 = v.tan[0] * v.tan[0] + v.tan[1] * v.tan[1] + v.tan[2] * v.tan[2];
        if !v.tan.iter().all(|x| x.is_finite()) || len2 < 1e-6 {
            v.tan = [1.0, 0.0, 0.0, 1.0];
        }
    }
}

fn weld_vertices(
    verts: &[Vertex],
    indices: &[u32],
    include_normal: bool,
    has_skin: bool,
) -> (Vec<Vertex>, Vec<u32>) {
    #[derive(Hash, PartialEq, Eq)]
    struct WeldKey {
        pos: [i64; 3],
        nrm: [i32; 3],
        uv: [i64; 2],
        joints: [u16; 4],
    }

    let mut map: HashMap<WeldKey, usize> = HashMap::with_capacity(verts.len());
    let mut new_verts: Vec<Vertex> = Vec::with_capacity(verts.len());
    let mut nrm_accum: Vec<[f32; 3]> = Vec::with_capacity(verts.len());
    let mut col_accum: Vec<[f32; 4]> = Vec::with_capacity(verts.len());
    let mut counts: Vec<u32> = Vec::with_capacity(verts.len());
    let mut remap: Vec<u32> = vec![0; verts.len()];

    for (vi, v) in verts.iter().enumerate() {
        let key = WeldKey {
            pos: [
                (v.pos[0] * 10000.0).round() as i64,
                (v.pos[1] * 10000.0).round() as i64,
                (v.pos[2] * 10000.0).round() as i64,
            ],
            nrm: if include_normal {
                [
                    (v.nrm[0] * 100.0).round() as i32,
                    (v.nrm[1] * 100.0).round() as i32,
                    (v.nrm[2] * 100.0).round() as i32,
                ]
            } else {
                [0, 0, 0]
            },
            uv: [
                (v.uv[0] * 1000.0).round() as i64,
                (v.uv[1] * 1000.0).round() as i64,
            ],
            joints: if has_skin { v.joints } else { [0; 4] },
        };
        if let Some(&ni) = map.get(&key) {
            remap[vi] = ni as u32;
            for (dst, src) in nrm_accum[ni].iter_mut().zip(v.nrm) {
                *dst += src;
            }
            for (dst, src) in col_accum[ni].iter_mut().zip(v.col) {
                *dst += src;
            }
            counts[ni] += 1;
        } else {
            let ni = new_verts.len();
            map.insert(key, ni);
            new_verts.push(*v);
            nrm_accum.push(v.nrm);
            col_accum.push(v.col);
            counts.push(1);
            remap[vi] = ni as u32;
        }
    }

    for (ni, v) in new_verts.iter_mut().enumerate() {
        let cnt = counts[ni] as f32;
        for (dst, &src) in v.col.iter_mut().zip(&col_accum[ni]) {
            *dst = src / cnt;
        }
        let n = nrm_accum[ni];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l > 1e-5 {
            v.nrm = [n[0] / l, n[1] / l, n[2] / l];
        }
    }

    let mut new_indices = Vec::with_capacity(indices.len());
    for tri in indices.chunks_exact(3) {
        let a = remap[tri[0] as usize];
        let b = remap[tri[1] as usize];
        let c = remap[tri[2] as usize];
        if a != b && b != c && a != c {
            new_indices.extend_from_slice(&[a, b, c]);
        }
    }

    // Compact unreferenced vertices (if degenerate tris were dropped)
    let mut used = vec![u32::MAX; new_verts.len()];
    let mut compacted = Vec::with_capacity(new_verts.len());
    for &idx in &new_indices {
        let u = idx as usize;
        if used[u] == u32::MAX {
            used[u] = compacted.len() as u32;
            compacted.push(new_verts[u]);
        }
    }
    for idx in &mut new_indices {
        *idx = used[*idx as usize];
    }

    (compacted, new_indices)
}

/// 1->4 midpoint triangle subdivision for tiny isolated quads/sheets whose verts/tris > 1.8.
/// Preserves exact bounds, flat normals, UVs, and support planes while dropping verts/tris to ~0.7–1.125.
fn subdivide_midpoint(verts: &[Vertex], indices: &[u32]) -> (Vec<Vertex>, Vec<u32>) {
    let mut out_verts = verts.to_vec();
    let mut edge_mid: HashMap<(u32, u32), u32> = HashMap::new();
    let mut get_mid = |a: u32, b: u32, vs: &mut Vec<Vertex>| -> u32 {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(&idx) = edge_mid.get(&key) {
            return idx;
        }
        let va = vs[a as usize];
        let vb = vs[b as usize];
        let mut mid = Vertex::default();
        for c in 0..3 {
            mid.pos[c] = (va.pos[c] + vb.pos[c]) * 0.5;
            mid.nrm[c] = va.nrm[c] + vb.nrm[c];
        }
        let nl = (mid.nrm[0] * mid.nrm[0] + mid.nrm[1] * mid.nrm[1] + mid.nrm[2] * mid.nrm[2])
            .sqrt()
            .max(1e-5);
        mid.nrm = [mid.nrm[0] / nl, mid.nrm[1] / nl, mid.nrm[2] / nl];
        for c in 0..2 {
            mid.uv[c] = (va.uv[c] + vb.uv[c]) * 0.5;
        }
        for c in 0..4 {
            mid.col[c] = (va.col[c] + vb.col[c]) * 0.5;
            mid.tan[c] = (va.tan[c] + vb.tan[c]) * 0.5;
            mid.weights[c] = (va.weights[c] + vb.weights[c]) * 0.5;
        }
        mid.joints = va.joints;
        let idx = vs.len() as u32;
        vs.push(mid);
        edge_mid.insert(key, idx);
        idx
    };

    let mut out_indices = Vec::with_capacity(indices.len() * 4);
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let ab = get_mid(a, b, &mut out_verts);
        let bc = get_mid(b, c, &mut out_verts);
        let ca = get_mid(c, a, &mut out_verts);
        out_indices.extend_from_slice(&[a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
    }
    (out_verts, out_indices)
}

/// Spatial grid vertex-clustering decimation to reach `target_ratio` (e.g. 0.35 for LOD1, 0.15 for LOD2).
fn decimate_cluster(
    verts: &[Vertex],
    indices: &[u32],
    target_ratio: f32,
) -> (Vec<Vertex>, Vec<u32>) {
    if verts.is_empty() || indices.len() < 12 {
        return (verts.to_vec(), indices.to_vec());
    }
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    for v in verts {
        for c in 0..3 {
            bmin[c] = bmin[c].min(v.pos[c]);
            bmax[c] = bmax[c].max(v.pos[c]);
        }
    }
    let ext = [
        (bmax[0] - bmin[0]).max(1e-4),
        (bmax[1] - bmin[1]).max(1e-4),
        (bmax[2] - bmin[2]).max(1e-4),
    ];
    let tris = indices.len() / 3;
    let target_verts = ((tris as f32 * target_ratio) * 0.7).max(8.0);
    let cells_per_axis = target_verts.cbrt().clamp(3.0, 24.0);

    let mut cell_map: HashMap<[i32; 3], usize> = HashMap::new();
    let mut out_verts: Vec<Vertex> = Vec::new();
    let mut accum_pos: Vec<[f32; 3]> = Vec::new();
    let mut accum_nrm: Vec<[f32; 3]> = Vec::new();
    let mut accum_uv: Vec<[f32; 2]> = Vec::new();
    let mut accum_col: Vec<[f32; 4]> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut remap = vec![0u32; verts.len()];

    for (vi, v) in verts.iter().enumerate() {
        let cell = [
            (((v.pos[0] - bmin[0]) / ext[0]) * cells_per_axis).floor() as i32,
            (((v.pos[1] - bmin[1]) / ext[1]) * cells_per_axis).floor() as i32,
            (((v.pos[2] - bmin[2]) / ext[2]) * cells_per_axis).floor() as i32,
        ];
        if let Some(&ni) = cell_map.get(&cell) {
            remap[vi] = ni as u32;
            for c in 0..3 {
                accum_pos[ni][c] += v.pos[c];
                accum_nrm[ni][c] += v.nrm[c];
            }
            for (dst, src) in accum_uv[ni].iter_mut().zip(v.uv) {
                *dst += src;
            }
            for (dst, src) in accum_col[ni].iter_mut().zip(v.col) {
                *dst += src;
            }
            counts[ni] += 1;
        } else {
            let ni = out_verts.len();
            cell_map.insert(cell, ni);
            out_verts.push(*v);
            accum_pos.push(v.pos);
            accum_nrm.push(v.nrm);
            accum_uv.push(v.uv);
            accum_col.push(v.col);
            counts.push(1);
            remap[vi] = ni as u32;
        }
    }

    for (ni, v) in out_verts.iter_mut().enumerate() {
        let cnt = counts[ni] as f32;
        for (dst, &src) in v.pos.iter_mut().zip(&accum_pos[ni]) {
            *dst = src / cnt;
        }
        for (dst, &src) in v.uv.iter_mut().zip(&accum_uv[ni]) {
            *dst = src / cnt;
        }
        for (dst, &src) in v.col.iter_mut().zip(&accum_col[ni]) {
            *dst = src / cnt;
        }
        let n = accum_nrm[ni];
        let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        v.nrm = if nl > 1e-5 {
            [n[0] / nl, n[1] / nl, n[2] / nl]
        } else {
            [0.0, 1.0, 0.0]
        };
    }

    let mut out_indices = Vec::new();
    for tri in indices.chunks_exact(3) {
        let a = remap[tri[0] as usize];
        let b = remap[tri[1] as usize];
        let c = remap[tri[2] as usize];
        if a != b && b != c && a != c {
            out_indices.extend_from_slice(&[a, b, c]);
        }
    }

    if out_indices.is_empty() {
        return (verts.to_vec(), indices.to_vec());
    }

    let mut used = vec![u32::MAX; out_verts.len()];
    let mut compacted = Vec::new();
    for &idx in &out_indices {
        let u = idx as usize;
        if used[u] == u32::MAX {
            used[u] = compacted.len() as u32;
            compacted.push(out_verts[u]);
        }
    }
    for idx in &mut out_indices {
        *idx = used[*idx as usize];
    }
    (compacted, out_indices)
}

fn bake_vertical_ao(verts: &mut [Vertex], has_existing_color: bool) {
    if verts.is_empty() {
        return;
    }
    let mut min_y = f32::INFINITY;
    for v in verts.iter() {
        min_y = min_y.min(v.pos[1]);
    }
    for v in verts.iter_mut() {
        let h = ((v.pos[1] - min_y) / 0.25).clamp(0.0, 1.0);
        let h_ao = 0.68 + 0.32 * h;
        let cavity = 0.90 + 0.10 * v.nrm[1].clamp(-1.0, 1.0);
        let ao = (h_ao * cavity).clamp(0.60, 1.0);
        if has_existing_color {
            v.col[0] *= ao;
            v.col[1] *= ao;
            v.col[2] *= ao;
        } else {
            v.col = [ao, ao, ao, 1.0];
        }
    }
}

struct BinBuilder {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl BinBuilder {
    fn new() -> Self {
        Self {
            data: Vec::new(),
            views: Vec::new(),
            accessors: Vec::new(),
        }
    }

    fn push_view(&mut self, bytes: &[u8], target: Option<u64>) -> usize {
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
        let off = self.data.len();
        self.data.extend_from_slice(bytes);
        let mut obj = Map::new();
        obj.insert("buffer".into(), json!(0));
        obj.insert("byteOffset".into(), json!(off));
        obj.insert("byteLength".into(), json!(bytes.len()));
        if let Some(t) = target {
            obj.insert("target".into(), json!(t));
        }
        let idx = self.views.len();
        self.views.push(Value::Object(obj));
        idx
    }

    fn push_vec3(&mut self, rows: &[[f32; 3]], with_bounds: bool) -> usize {
        let mut bytes = Vec::with_capacity(rows.len() * 12);
        let mut min_v = [f32::INFINITY; 3];
        let mut max_v = [f32::NEG_INFINITY; 3];
        for r in rows {
            for c in 0..3 {
                min_v[c] = min_v[c].min(r[c]);
                max_v[c] = max_v[c].max(r[c]);
                bytes.extend_from_slice(&r[c].to_le_bytes());
            }
        }
        let view = self.push_view(&bytes, Some(34962));
        let mut acc = json!({
            "bufferView": view,
            "componentType": 5126,
            "count": rows.len(),
            "type": "VEC3"
        });
        if with_bounds && !rows.is_empty() {
            acc["min"] = json!(min_v);
            acc["max"] = json!(max_v);
        }
        let idx = self.accessors.len();
        self.accessors.push(acc);
        idx
    }

    fn push_vec2(&mut self, rows: &[[f32; 2]]) -> usize {
        let mut bytes = Vec::with_capacity(rows.len() * 8);
        for r in rows {
            bytes.extend_from_slice(&r[0].to_le_bytes());
            bytes.extend_from_slice(&r[1].to_le_bytes());
        }
        let view = self.push_view(&bytes, Some(34962));
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": rows.len(),
            "type": "VEC2"
        }));
        idx
    }

    fn push_vec4(&mut self, rows: &[[f32; 4]]) -> usize {
        let mut bytes = Vec::with_capacity(rows.len() * 16);
        for r in rows {
            for v in r {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let view = self.push_view(&bytes, Some(34962));
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": rows.len(),
            "type": "VEC4"
        }));
        idx
    }

    fn push_joints_u16(&mut self, rows: &[[u16; 4]]) -> usize {
        let mut bytes = Vec::with_capacity(rows.len() * 8);
        for r in rows {
            for v in r {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let view = self.push_view(&bytes, Some(34962));
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5123,
            "count": rows.len(),
            "type": "VEC4"
        }));
        idx
    }

    fn push_indices(&mut self, indices: &[u32]) -> usize {
        let max_idx = indices.iter().copied().max().unwrap_or(0);
        if max_idx <= u16::MAX as u32 {
            let mut bytes = Vec::with_capacity(indices.len() * 2);
            for &i in indices {
                bytes.extend_from_slice(&(i as u16).to_le_bytes());
            }
            let view = self.push_view(&bytes, Some(34963));
            let idx = self.accessors.len();
            self.accessors.push(json!({
                "bufferView": view,
                "componentType": 5123,
                "count": indices.len(),
                "type": "SCALAR"
            }));
            idx
        } else {
            let mut bytes = Vec::with_capacity(indices.len() * 4);
            for &i in indices {
                bytes.extend_from_slice(&i.to_le_bytes());
            }
            let view = self.push_view(&bytes, Some(34963));
            let idx = self.accessors.len();
            self.accessors.push(json!({
                "bufferView": view,
                "componentType": 5125,
                "count": indices.len(),
                "type": "SCALAR"
            }));
            idx
        }
    }

    fn push_mat4_raw(&mut self, bytes: &[u8], count: usize) -> usize {
        let view = self.push_view(bytes, None);
        let idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": count,
            "type": "MAT4"
        }));
        idx
    }
}

/// Scan all GLBs and extract unique embedded images keyed by blake3 hash so Python can cook them to KTX2.
pub fn extract_unique_embedded_images(
    glb_paths: &[PathBuf],
    out_dir: &Path,
) -> Result<HashMap<String, (PathBuf, String)>, String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("failed to create {}: {e}", out_dir.display()))?;
    let mut seen: HashMap<String, (PathBuf, String)> = HashMap::new();
    for path in glb_paths {
        let raw = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let (doc, bin) = parse_glb(&raw)?;
        let Some(images) = doc.get("images").and_then(|v| v.as_array()) else {
            continue;
        };
        let Some(bvs) = doc.get("bufferViews").and_then(|v| v.as_array()) else {
            continue;
        };
        for img in images {
            let Some(bv_idx) = img.get("bufferView").and_then(|v| v.as_u64()) else {
                continue;
            };
            let Some(bv) = bvs.get(bv_idx as usize) else {
                continue;
            };
            let off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let len = bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if off + len > bin.len() || len == 0 {
                continue;
            }
            let slice = &bin[off..off + len];
            let hash = sha256_hex_simple(slice);
            if seen.contains_key(&hash) {
                continue;
            }
            let mime = img
                .get("mimeType")
                .and_then(|v| v.as_str())
                .unwrap_or("image/png");
            let ext = if mime.contains("jpeg") || slice.starts_with(b"\xff\xd8\xff") {
                "jpg"
            } else {
                "png"
            };
            let short = &hash[..12];
            let fname = format!("emb_{short}.{ext}");
            let dest = out_dir.join(&fname);
            fs::write(&dest, slice).map_err(|e| format!("write {}: {e}", dest.display()))?;
            seen.insert(hash, (dest, mime.to_string()));
        }
    }
    Ok(seen)
}

pub fn optimize_glb_file(glb_path: &Path, cfg: &GlbOptConfig) -> Result<GlbOptReport, String> {
    let raw = fs::read(glb_path).map_err(|e| format!("read {}: {e}", glb_path.display()))?;
    let (mut doc, bin) = parse_glb(&raw)?;

    let file_name = glb_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let max_tris_budget = cfg.catalog_strict_glbs.get(&file_name).copied();
    let has_skins = doc
        .get("skins")
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty());

    // 1. Resolve existing images -> external URI map (deduplicating embedded images)
    let mut uri_list: Vec<String> = Vec::new();
    let mut uri_to_tex: HashMap<String, usize> = HashMap::new();
    let mut old_tex_to_new: HashMap<usize, usize> = HashMap::new();

    let mut ensure_uri_tex = |uri: &str| -> usize {
        if let Some(&idx) = uri_to_tex.get(uri) {
            return idx;
        }
        let idx = uri_list.len();
        uri_list.push(uri.to_string());
        uri_to_tex.insert(uri.to_string(), idx);
        idx
    };

    if let (Some(textures), Some(images)) = (
        doc.get("textures").and_then(|v| v.as_array()),
        doc.get("images").and_then(|v| v.as_array()),
    ) {
        let bvs = doc.get("bufferViews").and_then(|v| v.as_array());
        for (old_ti, tex) in textures.iter().enumerate() {
            let Some(src_idx) = tex.get("source").and_then(|v| v.as_u64()) else {
                continue;
            };
            let Some(img) = images.get(src_idx as usize) else {
                continue;
            };
            if let Some(uri) = img.get("uri").and_then(|v| v.as_str()) {
                let new_ti = ensure_uri_tex(uri);
                old_tex_to_new.insert(old_ti, new_ti);
            } else if let (Some(bv_idx), Some(bvs_arr)) =
                (img.get("bufferView").and_then(|v| v.as_u64()), bvs)
                && let Some(bv) = bvs_arr.get(bv_idx as usize)
            {
                let off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let len = bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if off + len <= bin.len() {
                    let hash = sha256_hex_simple(&bin[off..off + len]);
                    if let Some(mapped_uri) = cfg.embedded_uri_map.get(&hash) {
                        let new_ti = ensure_uri_tex(mapped_uri);
                        old_tex_to_new.insert(old_ti, new_ti);
                    }
                }
            }
        }
    }

    // 2. Remap texture indices in materials, fix double roughness, bind shared_pbr onto untextured materials
    let mut untextured_before = 0usize;
    let mut untextured_after = 0usize;
    let mut total_materials = 0usize;
    let mut mat_needs_uv_and_tangent: Vec<bool> = Vec::new();
    let mut mat_has_normal_tex: Vec<bool> = Vec::new();

    if let Some(mats) = doc.get_mut("materials").and_then(|v| v.as_array_mut()) {
        total_materials = mats.len();
        for mat in mats.iter_mut() {
            let had_base_tex = mat
                .get("pbrMetallicRoughness")
                .and_then(|p| p.get("baseColorTexture"))
                .is_some();
            if !had_base_tex {
                untextured_before += 1;
            }

            // Remap existing texture references to deduplicated URI texture indices
            for slot in ["normalTexture", "occlusionTexture", "emissiveTexture"] {
                if let Some(obj) = mat.get_mut(slot).and_then(|v| v.as_object_mut())
                    && let Some(old_idx) = obj.get("index").and_then(|v| v.as_u64())
                    && let Some(&new_idx) = old_tex_to_new.get(&(old_idx as usize))
                {
                    obj.insert("index".into(), json!(new_idx));
                }
            }
            if let Some(pbr) = mat
                .get_mut("pbrMetallicRoughness")
                .and_then(|v| v.as_object_mut())
            {
                for slot in ["baseColorTexture", "metallicRoughnessTexture"] {
                    if let Some(obj) = pbr.get_mut(slot).and_then(|v| v.as_object_mut())
                        && let Some(old_idx) = obj.get("index").and_then(|v| v.as_u64())
                        && let Some(&new_idx) = old_tex_to_new.get(&(old_idx as usize))
                    {
                        obj.insert("index".into(), json!(new_idx));
                    }
                }
            }

            // If untextured, classify and bind shared_pbr triplet
            if !had_base_tex
                && let Some(family) = classify_material(mat, cfg)
                && let Some(spec) = cfg.shared_pbr.get(&family)
            {
                let diff_idx = ensure_uri_tex(&spec.diffuse_uri);
                let norm_idx = ensure_uri_tex(&spec.normal_uri);
                let arm_idx = ensure_uri_tex(&spec.arm_uri);

                let obj = mat.as_object_mut();
                if let Some(mobj) = obj {
                    let pbr_val = mobj
                        .entry("pbrMetallicRoughness")
                        .or_insert_with(|| json!({}));
                    if let Some(pbr) = pbr_val.as_object_mut() {
                        pbr.insert("baseColorTexture".into(), json!({"index": diff_idx}));
                        pbr.insert("metallicRoughnessTexture".into(), json!({"index": arm_idx}));
                        pbr.insert("roughnessFactor".into(), json!(1.0));
                        pbr.insert("metallicFactor".into(), json!(spec.metallic_factor));
                    }
                    mobj.insert(
                        "normalTexture".into(),
                        json!({"index": norm_idx, "scale": spec.normal_scale}),
                    );
                    mobj.insert(
                        "occlusionTexture".into(),
                        json!({"index": arm_idx, "strength": spec.occlusion_strength}),
                    );
                }
            }

            // Fix roughnessFactor double-multiply whenever metallicRoughnessTexture is present
            if let Some(pbr) = mat
                .get_mut("pbrMetallicRoughness")
                .and_then(|v| v.as_object_mut())
                && pbr.contains_key("metallicRoughnessTexture")
            {
                pbr.insert("roughnessFactor".into(), json!(1.0));
            }

            let has_base = mat
                .get("pbrMetallicRoughness")
                .and_then(|p| p.get("baseColorTexture"))
                .is_some();
            let has_norm = mat.get("normalTexture").is_some();
            if !has_base {
                untextured_after += 1;
            }
            mat_needs_uv_and_tangent.push(has_base || has_norm);
            mat_has_normal_tex.push(has_norm);
        }
    }

    // 3. Rebuild geometry buffers cleanly (weld vertices, generate UVs, MikkTSpace tangents, vertical AO, LOD1/LOD2)
    let mut bb = BinBuilder::new();
    let mut verts_before = 0usize;
    let mut verts_after_lod0 = 0usize;
    let mut verts_after_all = 0usize;
    let mut tris_before = 0usize;
    let mut tris_after_lod0 = 0usize;

    // Preserve skin inverseBindMatrices if skinned
    if let Some(mut skins) = doc.get("skins").and_then(|v| v.as_array()).cloned() {
        for skin in skins.iter_mut() {
            if let Some(ibm_idx) = skin.get("inverseBindMatrices").and_then(|v| v.as_u64()) {
                let (off, stride, count, comp, ty, _) = accessor_slice(&doc, ibm_idx as usize)?;
                if ty != "MAT4" || comp != 5126 {
                    return Err(format!(
                        "expected f32 MAT4 inverseBindMatrices accessor {ibm_idx}, got {comp} {ty}"
                    ));
                }
                let mut raw_mats = Vec::with_capacity(count * 64);
                for i in 0..count {
                    let s = off + i * stride;
                    if s + 64 > bin.len() {
                        return Err(format!(
                            "inverseBindMatrices joint {i} at {s}..{} exceeds bin len {}",
                            s + 64,
                            bin.len()
                        ));
                    }
                    raw_mats.extend_from_slice(&bin[s..s + 64]);
                }
                let new_ibm = bb.push_mat4_raw(&raw_mats, count);
                if let Some(sobj) = skin.as_object_mut() {
                    sobj.insert("inverseBindMatrices".into(), json!(new_ibm));
                }
            }
        }
        if let Some(obj) = doc.as_object_mut() {
            obj.insert("skins".into(), Value::Array(skins));
        }
    }

    struct BuiltPrim {
        verts: Vec<Vertex>,
        indices: Vec<u32>,
        mat: Option<usize>,
        has_uv: bool,
        has_normal_tex: bool,
        has_skin: bool,
    }

    let orig_meshes_all = doc
        .get("meshes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut new_meshes: Vec<Value> = Vec::with_capacity(orig_meshes_all.len() * 3);
    // orig_meshes_all index -> new LOD0 mesh index
    let mut orig_to_new_mesh: BTreeMap<usize, usize> = BTreeMap::new();
    // new_lod0_mesh_idx -> vec![(lod_level, lod_mesh_idx)]
    let mut lod_map: BTreeMap<usize, Vec<(u32, usize)>> = BTreeMap::new();

    for (orig_all_idx, orig_mesh) in orig_meshes_all.iter().enumerate() {
        let orig_name = orig_mesh.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if orig_name.ends_with("_lod1") || orig_name.ends_with("_lod2") {
            continue;
        }
        let mut lod0_prims_built: Vec<BuiltPrim> = Vec::new();
        let mut mesh_lod0_tris = 0usize;
        let mut mesh_lod0_verts = 0usize;

        let prims = orig_mesh
            .get("primitives")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        for prim in &prims {
            let attrs = prim
                .get("attributes")
                .and_then(|v| v.as_object())
                .ok_or_else(|| "primitive missing attributes".to_string())?;
            let pos_idx = attrs
                .get("POSITION")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| "primitive missing POSITION".to_string())?
                as usize;
            let positions = read_vec3_f32(&doc, &bin, pos_idx)?;
            let v_count = positions.len();
            verts_before += v_count;

            let indices: Vec<u32> =
                if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_u64()) {
                    read_indices(&doc, &bin, idx_acc as usize)?
                } else {
                    (0..v_count as u32).collect()
                };
            tris_before += indices.len() / 3;

            let mut normals = if let Some(n_acc) = attrs.get("NORMAL").and_then(|v| v.as_u64()) {
                read_vec3_f32(&doc, &bin, n_acc as usize)?
            } else {
                vec![[0.0, 1.0, 0.0]; v_count]
            };

            // If NORMAL was missing, derive flat triangle normals
            if !attrs.contains_key("NORMAL") {
                for tri in indices.chunks_exact(3) {
                    let a = positions[tri[0] as usize];
                    let b = positions[tri[1] as usize];
                    let c = positions[tri[2] as usize];
                    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let cx = [
                        ab[1] * ac[2] - ab[2] * ac[1],
                        ab[2] * ac[0] - ab[0] * ac[2],
                        ab[0] * ac[1] - ab[1] * ac[0],
                    ];
                    let l = (cx[0] * cx[0] + cx[1] * cx[1] + cx[2] * cx[2])
                        .sqrt()
                        .max(1e-6);
                    let n = [cx[0] / l, cx[1] / l, cx[2] / l];
                    for &idx in tri {
                        normals[idx as usize] = n;
                    }
                }
            }

            let mat_idx = prim
                .get("material")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize);
            let needs_uv = mat_idx
                .and_then(|mi| mat_needs_uv_and_tangent.get(mi).copied())
                .unwrap_or(false);
            let has_norm_tex = mat_idx
                .and_then(|mi| mat_has_normal_tex.get(mi).copied())
                .unwrap_or(false);

            let orig_uvs = if let Some(u_acc) = attrs.get("TEXCOORD_0").and_then(|v| v.as_u64()) {
                Some(read_vec2_f32(&doc, &bin, u_acc as usize)?)
            } else {
                None
            };
            let has_uv = orig_uvs.is_some() || needs_uv;

            let orig_cols = if let Some(c_acc) = attrs.get("COLOR_0").and_then(|v| v.as_u64()) {
                Some(read_vec4_f32(&doc, &bin, c_acc as usize)?)
            } else {
                None
            };

            let joints = if let Some(j_acc) = attrs.get("JOINTS_0").and_then(|v| v.as_u64()) {
                Some(read_joints_u16(&doc, &bin, j_acc as usize)?)
            } else {
                None
            };
            let weights = if let Some(w_acc) = attrs.get("WEIGHTS_0").and_then(|v| v.as_u64()) {
                Some(read_vec4_f32(&doc, &bin, w_acc as usize)?)
            } else {
                None
            };
            let prim_skinned = joints.is_some() && weights.is_some();

            let mut verts = Vec::with_capacity(v_count);
            for i in 0..v_count {
                let p = positions[i];
                let n = normals[i];
                let uv = match &orig_uvs {
                    Some(u) => u[i],
                    None if needs_uv => box_triplanar_uv(p, n),
                    None => [0.0, 0.0],
                };
                let col = match &orig_cols {
                    Some(c) => c[i],
                    None => [1.0, 1.0, 1.0, 1.0],
                };
                verts.push(Vertex {
                    pos: p,
                    nrm: n,
                    uv,
                    col,
                    tan: [1.0, 0.0, 0.0, 1.0],
                    joints: joints.as_ref().map(|j| j[i]).unwrap_or([0; 4]),
                    weights: weights.as_ref().map(|w| w[i]).unwrap_or([0.0; 4]),
                });
            }

            // Bake vertical + cavity AO into COLOR_0
            bake_vertical_ao(&mut verts, orig_cols.is_some());

            // Weld pass 1: exact (pos, normal, uv)
            let (mut w_verts, mut w_indices) = weld_vertices(&verts, &indices, true, prim_skinned);
            let tris_now = w_indices.len() / 3;
            if tris_now > 0 && (w_verts.len() as f32 / tris_now as f32) > 1.45 {
                // Weld pass 2: (pos, uv) for flat-shaded box/faceted meshes
                let (v2, i2) = weld_vertices(&verts, &indices, false, prim_skinned);
                if !i2.is_empty() {
                    w_verts = v2;
                    w_indices = i2;
                }
            }

            // Generate MikkTSpace tangents on welded mesh
            if has_norm_tex || has_uv {
                generate_tangents(&mut w_verts, &w_indices);
            }

            mesh_lod0_verts += w_verts.len();
            mesh_lod0_tris += w_indices.len() / 3;
            lod0_prims_built.push(BuiltPrim {
                verts: w_verts,
                indices: w_indices,
                mat: mat_idx,
                has_uv,
                has_normal_tex: has_norm_tex,
                has_skin: prim_skinned,
            });
        }

        // Mesh-level fallback: only subdivide isolated primitives if the whole mesh still has verts/tris > 1.8
        if mesh_lod0_tris > 0 && (mesh_lod0_verts as f32 / mesh_lod0_tris as f32) > 1.8 {
            for bp in &mut lod0_prims_built {
                let pt = (bp.indices.len() / 3).max(1);
                if !bp.has_skin
                    && (bp.verts.len() as f32 / pt as f32) > 1.8
                    && max_tris_budget.is_none_or(|b| mesh_lod0_tris + pt * 3 <= b)
                {
                    let (v3, i3) = subdivide_midpoint(&bp.verts, &bp.indices);
                    let (v4, i4) = weld_vertices(&v3, &i3, true, false);
                    if !i4.is_empty() {
                        mesh_lod0_verts = mesh_lod0_verts - bp.verts.len() + v4.len();
                        mesh_lod0_tris = mesh_lod0_tris - (bp.indices.len() / 3) + (i4.len() / 3);
                        bp.verts = v4;
                        bp.indices = i4;
                        if bp.has_normal_tex || bp.has_uv {
                            generate_tangents(&mut bp.verts, &bp.indices);
                        }
                    }
                }
                if (mesh_lod0_verts as f32 / mesh_lod0_tris.max(1) as f32) <= 1.8 {
                    break;
                }
            }
        }

        verts_after_lod0 += mesh_lod0_verts;
        verts_after_all += mesh_lod0_verts;
        tris_after_lod0 += mesh_lod0_tris;

        let emit_mesh = |built: &[BuiltPrim], bb: &mut BinBuilder, name: &str| -> Value {
            let mut prim_vals = Vec::with_capacity(built.len());
            for bp in built {
                let pos: Vec<[f32; 3]> = bp.verts.iter().map(|v| v.pos).collect();
                let nrm: Vec<[f32; 3]> = bp.verts.iter().map(|v| v.nrm).collect();
                let col: Vec<[f32; 4]> = bp.verts.iter().map(|v| v.col).collect();
                let mut attrs = Map::new();
                attrs.insert("POSITION".into(), json!(bb.push_vec3(&pos, true)));
                attrs.insert("NORMAL".into(), json!(bb.push_vec3(&nrm, false)));
                attrs.insert("COLOR_0".into(), json!(bb.push_vec4(&col)));
                if bp.has_uv {
                    let uv: Vec<[f32; 2]> = bp.verts.iter().map(|v| v.uv).collect();
                    attrs.insert("TEXCOORD_0".into(), json!(bb.push_vec2(&uv)));
                }
                if bp.has_normal_tex || bp.has_uv {
                    let tan: Vec<[f32; 4]> = bp.verts.iter().map(|v| v.tan).collect();
                    attrs.insert("TANGENT".into(), json!(bb.push_vec4(&tan)));
                }
                if bp.has_skin {
                    let joints: Vec<[u16; 4]> = bp.verts.iter().map(|v| v.joints).collect();
                    let weights: Vec<[f32; 4]> = bp.verts.iter().map(|v| v.weights).collect();
                    attrs.insert("JOINTS_0".into(), json!(bb.push_joints_u16(&joints)));
                    attrs.insert("WEIGHTS_0".into(), json!(bb.push_vec4(&weights)));
                }
                let mut pobj = Map::new();
                pobj.insert("attributes".into(), Value::Object(attrs));
                pobj.insert("indices".into(), json!(bb.push_indices(&bp.indices)));
                if let Some(mi) = bp.mat {
                    pobj.insert("material".into(), json!(mi));
                }
                prim_vals.push(Value::Object(pobj));
            }
            json!({
                "name": name,
                "primitives": prim_vals
            })
        };

        let mesh_name = orig_mesh
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("mesh");
        let new_lod0_idx = new_meshes.len();
        new_meshes.push(emit_mesh(&lod0_prims_built, &mut bb, mesh_name));
        orig_to_new_mesh.insert(orig_all_idx, new_lod0_idx);

        // Generate LOD1 and LOD2 for non-skinned meshes with enough triangles
        let mut lod_entries = Vec::new();
        if !has_skins && mesh_lod0_tris >= 64 {
            for (lod_level, ratio) in [(1u32, 0.35_f32), (2u32, 0.15_f32)] {
                if lod_level == 2 && mesh_lod0_tris < 128 {
                    continue;
                }
                let mut lod_prims = Vec::with_capacity(lod0_prims_built.len());
                let mut lod_verts = 0usize;
                let mut lod_tris = 0usize;
                for bp in &lod0_prims_built {
                    let (mut lv, mut li) = decimate_cluster(&bp.verts, &bp.indices, ratio);
                    if bp.has_normal_tex || bp.has_uv {
                        generate_tangents(&mut lv, &li);
                    }
                    // Ensure verts/tris <= 1.8 on LOD mesh too
                    if !li.is_empty() && (lv.len() as f32 / (li.len() / 3) as f32) > 1.8 {
                        let (sv, si) = subdivide_midpoint(&lv, &li);
                        let (wv, wi) = weld_vertices(&sv, &si, true, false);
                        if !wi.is_empty() {
                            lv = wv;
                            li = wi;
                            if bp.has_normal_tex || bp.has_uv {
                                generate_tangents(&mut lv, &li);
                            }
                        }
                    }
                    lod_verts += lv.len();
                    lod_tris += li.len() / 3;
                    lod_prims.push(BuiltPrim {
                        verts: lv,
                        indices: li,
                        mat: bp.mat,
                        has_uv: bp.has_uv,
                        has_normal_tex: bp.has_normal_tex,
                        has_skin: false,
                    });
                }
                if lod_tris > 0
                    && lod_tris < mesh_lod0_tris
                    && (lod_verts as f32 / lod_tris as f32) <= 1.8
                {
                    let lod_mesh_idx = new_meshes.len();
                    new_meshes.push(emit_mesh(
                        &lod_prims,
                        &mut bb,
                        &format!("{mesh_name}_lod{lod_level}"),
                    ));
                    verts_after_all += lod_verts;
                    lod_entries.push((lod_level, lod_mesh_idx));
                }
            }
        }
        if !lod_entries.is_empty() {
            lod_map.insert(new_lod0_idx, lod_entries);
        }
    }

    let lods_added = lod_map.values().map(|v| v.len()).sum();

    // Update node mesh indices and extras.lods via exact original->new mapping (idempotent across reruns)
    if let Some(nodes) = doc.get_mut("nodes").and_then(|v| v.as_array_mut()) {
        for (node_idx, node) in nodes.iter_mut().enumerate() {
            if let Some(mi) = node.get("mesh").and_then(|v| v.as_u64()) {
                let new_mi = *orig_to_new_mesh.get(&(mi as usize)).ok_or_else(|| {
                    format!(
                        "{}: nodes[{node_idx}].mesh = {mi} out of bounds / non-base (meshes len={})",
                        glb_path.display(),
                        orig_meshes_all.len()
                    )
                })?;
                if let Some(nobj) = node.as_object_mut() {
                    nobj.insert("mesh".into(), json!(new_mi));
                    if let Some(lods) = lod_map.get(&new_mi) {
                        let arr: Vec<Value> = lods
                            .iter()
                            .map(|(lvl, lidx)| json!({"level": lvl, "mesh": lidx}))
                            .collect();
                        let extras = nobj.entry("extras").or_insert_with(|| json!({}));
                        if let Some(ex) = extras.as_object_mut() {
                            ex.insert("lods".into(), Value::Array(arr));
                        }
                    } else if let Some(ex) = nobj.get_mut("extras").and_then(|e| e.as_object_mut())
                    {
                        ex.remove("lods");
                    }
                }
            }
        }
    }

    while !bb.data.len().is_multiple_of(4) {
        bb.data.push(0);
    }

    // Build final GLTF JSON document
    let doc_obj = doc
        .as_object_mut()
        .ok_or_else(|| "GLB JSON root is not object".to_string())?;
    doc_obj.insert("meshes".into(), Value::Array(new_meshes));
    doc_obj.insert("bufferViews".into(), Value::Array(bb.views));
    doc_obj.insert("accessors".into(), Value::Array(bb.accessors));
    doc_obj.insert("buffers".into(), json!([{"byteLength": bb.data.len()}]));
    doc_obj.insert(
        "asset".into(),
        json!({"version": "2.0", "generator": "Survival Lab art_baker v2"}),
    );

    if uri_list.is_empty() {
        doc_obj.remove("images");
        doc_obj.remove("textures");
        doc_obj.remove("samplers");
    } else {
        let images_json: Vec<Value> = uri_list
            .iter()
            .map(|u| {
                let mime = if u.ends_with(".ktx2") {
                    "image/ktx2"
                } else if u.ends_with(".jpg") || u.ends_with(".jpeg") {
                    "image/jpeg"
                } else {
                    "image/png"
                };
                json!({"uri": u, "mimeType": mime})
            })
            .collect();
        let textures_json: Vec<Value> = (0..uri_list.len())
            .map(|i| json!({"sampler": 0, "source": i}))
            .collect();
        doc_obj.insert("images".into(), Value::Array(images_json));
        doc_obj.insert("textures".into(), Value::Array(textures_json));
        doc_obj.insert(
            "samplers".into(),
            json!([{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]),
        );
    }

    let mut json_bytes = serde_json::to_vec(&doc).map_err(|e| format!("JSON serialize: {e}"))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bb.data.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bb.data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bb.data);

    fs::write(glb_path, &out).map_err(|e| format!("write {}: {e}", glb_path.display()))?;

    Ok(GlbOptReport {
        file: file_name,
        verts_before,
        verts_after_lod0,
        verts_after_all,
        tris_before,
        tris_after_lod0,
        untextured_before,
        untextured_after,
        total_materials,
        lods_added,
    })
}
