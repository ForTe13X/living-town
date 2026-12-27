#![warn(clippy::unwrap_used)]

mod glb_opt;
mod ktx2_codec;
mod material_ontology;
mod synth_cache;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use glb_opt::{
    GlbOptConfig, extract_unique_embedded_images, optimize_glb_file, remediate_fab_batch,
};
use ktx2_codec::{TargetFormat, decode_ktx2_to_rgba8, encode_single_png, run_raw_mips_manifest};
use material_ontology::{build_ontology_manifest, verify_shared_pbr_directory_parity};
use synth_cache::run_synth_cache_benchmark;

#[derive(Debug, Deserialize)]
struct DecodeBatchJob {
    input_ktx2: PathBuf,
    output_raw: PathBuf,
    #[serde(default)]
    level: usize,
}

#[derive(Debug, Deserialize)]
struct DecodeBatchManifest {
    jobs: Vec<DecodeBatchJob>,
}

#[derive(Debug, Serialize)]
struct DecodeBatchMeta {
    width: u32,
    height: u32,
    vk_format: u32,
    level_count: usize,
}

#[derive(Debug, Deserialize)]
struct GlbBatchManifest {
    config: GlbOptConfig,
    glbs: Vec<PathBuf>,
}

fn flag_value<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.windows(2).find(|w| w[0] == key).map(|w| w[1].as_str())
}

fn has_flag(args: &[String], key: &str) -> bool {
    args.iter().any(|a| a == key)
}

fn print_help() {
    println!(
        "art_baker v{} - self-contained BC7/BC5 KTX2 & GLB MikkTSpace/LOD baker\n\
         Subcommands:\n\
           encode-ktx2 --format bc7-srgb|bc7-unorm|bc5-unorm --input <png> --output <ktx2> [--fast] [--opaque] [--zero-dielectric-metal]\n\
           raw-mips --manifest <json>\n\
           decode-ktx2 --input <ktx2> [--output-png <png>] [--output-raw <bin>] [--level <n>]\n\
           decode-ktx2-batch --manifest <json>\n\
           extract-glb-images --models-dir <dir> --out-dir <dir> --manifest-out <json>\n\
           optimize-glb-batch --manifest <json> [--report-out <json>] [--rebake-ao]\n\
           remediate-fab-batch [--assets-dir <dir>] [--report-out <json>] [--dry-run]\n\
           dump-material-ontology [--output <json>] [--verify-shared-pbr <dir>]\n\
           synth-cache-bench [--cache-dir <dir>] [--tex-size <n>] [--unpack-dir <dir>] [--report-out <json>]",
        env!("CARGO_PKG_VERSION")
    );
}

fn run(args: &[String]) -> Result<(), String> {
    if args.is_empty() || has_flag(args, "--help") || has_flag(args, "-h") {
        print_help();
        return Ok(());
    }

    match args[0].as_str() {
        "encode-ktx2" => {
            let fmt_str =
                flag_value(args, "--format").ok_or_else(|| "missing --format".to_string())?;
            let fmt = TargetFormat::from_str_flag(fmt_str)?;
            let input = Path::new(
                flag_value(args, "--input").ok_or_else(|| "missing --input".to_string())?,
            );
            let output = Path::new(
                flag_value(args, "--output").ok_or_else(|| "missing --output".to_string())?,
            );
            let fast = has_flag(args, "--fast");
            let preserve_alpha = !has_flag(args, "--opaque");
            let zero_metal = has_flag(args, "--zero-dielectric-metal");
            let (w, h, lvls) =
                encode_single_png(input, output, fmt, preserve_alpha, fast, zero_metal)?;
            println!(
                "encoded {} -> {} ({w}x{h}, {lvls} levels, {:?})",
                input.display(),
                output.display(),
                fmt
            );
            Ok(())
        }
        "raw-mips" => {
            let manifest = Path::new(
                flag_value(args, "--manifest").ok_or_else(|| "missing --manifest".to_string())?,
            );
            let count = run_raw_mips_manifest(manifest)?;
            println!("compressed {count} raw-mip KTX2 textures");
            Ok(())
        }
        "decode-ktx2" => {
            let input = Path::new(
                flag_value(args, "--input").ok_or_else(|| "missing --input".to_string())?,
            );
            let level = flag_value(args, "--level")
                .map(|s| s.parse::<usize>())
                .transpose()
                .map_err(|e| format!("invalid --level: {e}"))?
                .unwrap_or(0);
            let decoded = decode_ktx2_to_rgba8(input)?;
            let rgba = decoded
                .levels_rgba
                .get(level)
                .ok_or_else(|| format!("level {level} out of range"))?;
            let mw = (decoded.width >> level).max(1);
            let mh = (decoded.height >> level).max(1);
            if let Some(png_out) = flag_value(args, "--output-png") {
                let img = image::RgbaImage::from_raw(mw, mh, rgba.clone())
                    .ok_or_else(|| "image dimension mismatch".to_string())?;
                img.save(png_out)
                    .map_err(|e| format!("failed to save {png_out}: {e}"))?;
            }
            if let Some(raw_out) = flag_value(args, "--output-raw") {
                fs::write(raw_out, rgba).map_err(|e| format!("failed to write {raw_out}: {e}"))?;
            }
            println!(
                "{}: vk_format={} {}x{} levels={}",
                input.display(),
                decoded.vk_format,
                decoded.width,
                decoded.height,
                decoded.levels_rgba.len()
            );
            Ok(())
        }
        "decode-ktx2-batch" => {
            let manifest_path = Path::new(
                flag_value(args, "--manifest").ok_or_else(|| "missing --manifest".to_string())?,
            );
            let text = fs::read_to_string(manifest_path)
                .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
            let manifest: DecodeBatchManifest =
                serde_json::from_str(&text).map_err(|e| format!("invalid decode manifest: {e}"))?;
            let meta: Vec<(String, DecodeBatchMeta)> = manifest
                .jobs
                .par_iter()
                .map(|job| -> Result<(String, DecodeBatchMeta), String> {
                    let decoded = decode_ktx2_to_rgba8(&job.input_ktx2)?;
                    let rgba = decoded
                        .levels_rgba
                        .get(job.level)
                        .ok_or_else(|| format!("level {} out of range", job.level))?;
                    if let Some(parent) = job.output_raw.parent() {
                        fs::create_dir_all(parent)
                            .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
                    }
                    fs::write(&job.output_raw, rgba)
                        .map_err(|e| format!("write {}: {e}", job.output_raw.display()))?;
                    let mw = (decoded.width >> job.level).max(1);
                    let mh = (decoded.height >> job.level).max(1);
                    Ok((
                        job.input_ktx2.to_string_lossy().to_string(),
                        DecodeBatchMeta {
                            width: mw,
                            height: mh,
                            vk_format: decoded.vk_format,
                            level_count: decoded.levels_rgba.len(),
                        },
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let map: HashMap<String, DecodeBatchMeta> = meta.into_iter().collect();
            if let Some(meta_out) = flag_value(args, "--meta-out") {
                let json_str = serde_json::to_string_pretty(&map)
                    .map_err(|e| format!("json serialize: {e}"))?;
                fs::write(meta_out, json_str).map_err(|e| format!("write {meta_out}: {e}"))?;
            }
            Ok(())
        }
        "extract-glb-images" => {
            let models_dir = Path::new(
                flag_value(args, "--models-dir")
                    .ok_or_else(|| "missing --models-dir".to_string())?,
            );
            let out_dir = Path::new(
                flag_value(args, "--out-dir").ok_or_else(|| "missing --out-dir".to_string())?,
            );
            let manifest_out = Path::new(
                flag_value(args, "--manifest-out")
                    .ok_or_else(|| "missing --manifest-out".to_string())?,
            );
            let mut glbs: Vec<PathBuf> = fs::read_dir(models_dir)
                .map_err(|e| format!("read_dir {}: {e}", models_dir.display()))?
                .filter_map(|e| e.ok().map(|x| x.path()))
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("glb"))
                .collect();
            glbs.sort();
            let extracted = extract_unique_embedded_images(&glbs, out_dir)?;
            let mut json_map = serde_json::Map::new();
            for (hash, (path, mime)) in extracted {
                json_map.insert(
                    hash,
                    serde_json::json!({
                        "file": path.to_string_lossy(),
                        "mime": mime
                    }),
                );
            }
            let payload = serde_json::to_string_pretty(&json_map)
                .map_err(|e| format!("json serialize: {e}"))?;
            fs::write(manifest_out, payload)
                .map_err(|e| format!("write {}: {e}", manifest_out.display()))?;
            println!(
                "extracted {} unique embedded images from {} GLBs",
                json_map.len(),
                glbs.len()
            );
            Ok(())
        }
        "optimize-glb-batch" => {
            let manifest_path = Path::new(
                flag_value(args, "--manifest").ok_or_else(|| "missing --manifest".to_string())?,
            );
            let text = fs::read_to_string(manifest_path)
                .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
            let mut manifest: GlbBatchManifest =
                serde_json::from_str(&text).map_err(|e| format!("invalid glb manifest: {e}"))?;
            if has_flag(args, "--rebake-ao") {
                manifest.config.rebake_ao = true;
            }
            let reports: Vec<_> = manifest
                .glbs
                .par_iter()
                .map(|p| optimize_glb_file(p, &manifest.config))
                .collect::<Result<Vec<_>, String>>()?;
            if let Some(report_out) = flag_value(args, "--report-out") {
                let json_str = serde_json::to_string_pretty(&reports)
                    .map_err(|e| format!("json serialize: {e}"))?;
                fs::write(report_out, json_str).map_err(|e| format!("write {report_out}: {e}"))?;
            }
            let vb: usize = reports.iter().map(|r| r.verts_before).sum();
            let va0: usize = reports.iter().map(|r| r.verts_after_lod0).sum();
            let vaa: usize = reports.iter().map(|r| r.verts_after_all).sum();
            let ub: usize = reports.iter().map(|r| r.untextured_before).sum();
            let ua: usize = reports.iter().map(|r| r.untextured_after).sum();
            let tm: usize = reports.iter().map(|r| r.total_materials).sum();
            let stripped: usize = reports.iter().map(|r| r.stripped_unsupported_attrs).sum();
            println!(
                "optimized {} GLBs: verts {vb} -> {va0} LOD0 ({vaa} incl LOD1/2), untextured {ub}/{tm} -> {ua}/{tm}, stripped_attrs={stripped}",
                reports.len()
            );
            Ok(())
        }
        "remediate-fab-batch" => {
            let assets_dir = Path::new(flag_value(args, "--assets-dir").unwrap_or("assets/kits"));
            let dry_run = has_flag(args, "--dry-run");
            let report = remediate_fab_batch(assets_dir, dry_run)?;
            if let Some(report_out) = flag_value(args, "--report-out") {
                let p = Path::new(report_out);
                if let Some(parent) = p.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
                }
                let json_str = serde_json::to_string_pretty(&report)
                    .map_err(|e| format!("json serialize report: {e}"))?;
                fs::write(p, json_str).map_err(|e| format!("write {report_out}: {e}"))?;
            }
            println!(
                "remediate-fab-batch dir={} dry_run={} total={} processed={} skipped={} modified={} renamed={} metal_snapped={} albedo_lifted={} uv_reproj={} lod1_added={} ubx={} ucp={} meta={}",
                report.assets_dir,
                report.dry_run,
                report.total_glbs,
                report.processed_glbs,
                report.skipped_glbs,
                report.modified_glbs,
                report.total_generic_names_renamed,
                report.total_metallic_snapped,
                report.total_crushed_albedo_lifted,
                report.total_uv_prims_reprojected,
                report.total_lod1_added,
                report.total_ubx_added,
                report.total_ucp_added,
                report.total_meta_stamped,
            );
            Ok(())
        }
        "dump-material-ontology" => {
            if let Some(shared_dir) = flag_value(args, "--verify-shared-pbr") {
                verify_shared_pbr_directory_parity(Path::new(shared_dir))?;
            }
            let manifest = build_ontology_manifest()?;
            let json_str = serde_json::to_string_pretty(&manifest)
                .map_err(|e| format!("json serialize ontology: {e}"))?;
            if let Some(out_path) = flag_value(args, "--output") {
                let p = Path::new(out_path);
                if let Some(parent) = p.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
                }
                fs::write(p, &json_str).map_err(|e| format!("write {out_path}: {e}"))?;
                println!(
                    "dumped {} unified physical/acoustic material specs -> {}",
                    manifest.family_count, out_path
                );
            } else {
                println!("{json_str}");
            }
            Ok(())
        }
        "synth-cache-bench" => {
            let cache_dir = flag_value(args, "--cache-dir").map(Path::new);
            let unpack_dir = flag_value(args, "--unpack-dir").map(Path::new);
            let tex_size = flag_value(args, "--tex-size")
                .map(|s| s.parse::<u32>())
                .transpose()
                .map_err(|e| format!("invalid --tex-size: {e}"))?
                .unwrap_or(128);
            let report = run_synth_cache_benchmark(cache_dir, tex_size, unpack_dir)?;
            if let Some(report_out) = flag_value(args, "--report-out") {
                let p = Path::new(report_out);
                if let Some(parent) = p.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
                }
                let json_str = serde_json::to_string_pretty(&report)
                    .map_err(|e| format!("json serialize report: {e}"))?;
                fs::write(p, json_str).map_err(|e| format!("write {report_out}: {e}"))?;
            }
            println!(
                "SYNTH_CACHE_BENCH recipes={} cache_dir={} raw_f32_bcn={}B raw_f32_rgba8={}B slsynth1={}B reduction_vs_f32_bcn={:.2}% reduction_vs_f32_rgba8={:.2}% o1_hits={}",
                report.recipe_count,
                report.cache_dir,
                report.total_raw_f32_plus_bcn_ktx2_bytes,
                report.total_raw_f32_plus_rgba8_ktx2_bytes,
                report.total_slsynth_bundle_bytes,
                report.aggregate_reduction_vs_f32_bcn_pct,
                report.aggregate_reduction_vs_f32_rgba8_pct,
                report.all_o1_hits_verified
            );
            for entry in &report.entries {
                println!(
                    "  [{}] family={} acoustic={} verts={} tex={}x{} ({} mips) raw_f32_bcn={}B -> slsynth1={}B (-{:.2}% vs f32+BCn, -{:.2}% vs f32+RGBA8) cold={:.1}ms warm_o1={:.1}us ({}B)",
                    entry.recipe_id,
                    entry.material_family,
                    entry.acoustic_class,
                    entry.vertex_count,
                    entry.tex_size,
                    entry.tex_size,
                    entry.mip_count,
                    entry.raw_f32_plus_bcn_ktx2_bytes,
                    entry.slsynth_bundle_bytes,
                    entry.reduction_vs_f32_bcn_pct,
                    entry.reduction_vs_f32_rgba8_pct,
                    entry.cold_synth_ms,
                    entry.warm_o1_probe_us,
                    entry.warm_probe_bytes_read
                );
            }
            Ok(())
        }
        other => Err(format!("unknown subcommand `{other}`")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(err) = run(&args) {
        eprintln!("art_baker error: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("art_baker_test_{name}_{nanos}"))
    }

    #[test]
    fn bc7_and_bc5_compress_and_ktx2_roundtrip() {
        let w = 16u32;
        let h = 16u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                rgba[i] = ((x * 16) as u8).saturating_add(8);
                rgba[i + 1] = ((y * 16) as u8).saturating_add(8);
                rgba[i + 2] = 200;
                rgba[i + 3] = ((x + y) * 8) as u8;
            }
        }
        let mips = ktx2_codec::build_rgba_mips(&rgba, w, h, true);
        assert_eq!(mips.len(), 5);
        let blocks: Vec<Vec<u8>> = mips
            .iter()
            .map(|(mw, mh, data)| ktx2_codec::compress_mip_bc7(data, *mw, *mh, true, true))
            .collect();
        let dir = temp_path("bc7");
        let ktx_path = dir.join("test.ktx2");
        ktx2_codec::write_ktx2_blocks(
            &ktx_path,
            ktx2::Format::BC7_SRGB_BLOCK,
            w,
            h,
            &blocks,
            "test",
        )
        .expect("write ktx2");
        let decoded = decode_ktx2_to_rgba8(&ktx_path).expect("decode ktx2");
        assert_eq!(decoded.vk_format, 146);
        assert_eq!(decoded.levels_rgba.len(), 5);
        assert_eq!(decoded.levels_rgba[0].len(), (w * h * 4) as usize);

        // Also test BC5 roundtrip
        let (n_mips, arm_mips) =
            ktx2_codec::build_normal_and_arm_mips_toksvig(&rgba, Some(&rgba), w, h, true);
        assert_eq!(n_mips.len(), 5);
        assert!(arm_mips.is_some());
        let bc5_blocks: Vec<Vec<u8>> = n_mips
            .iter()
            .map(|(mw, mh, data)| ktx2_codec::compress_mip_bc5(data, *mw, *mh))
            .collect();
        let bc5_path = dir.join("norm.ktx2");
        ktx2_codec::write_ktx2_blocks(
            &bc5_path,
            ktx2::Format::BC5_UNORM_BLOCK,
            w,
            h,
            &bc5_blocks,
            "test",
        )
        .expect("write bc5 ktx2");
        let dec_bc5 = decode_ktx2_to_rgba8(&bc5_path).expect("decode bc5 ktx2");
        assert_eq!(dec_bc5.vk_format, 141);
        assert_eq!(dec_bc5.levels_rgba.len(), 5);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn optimize_glb_welds_generates_tangents_and_binds_pbr() {
        use glb_opt::{GlbOptConfig, PbrFamilySpec};
        let dir = temp_path("glb");
        fs::create_dir_all(&dir).expect("mkdir");
        let glb_path = dir.join("test_prop.glb");

        // Build a minimal GLB with 24 unindexed box-like vertices (12 tris -> 2.0 verts/tri)
        let mut pos_bytes = Vec::new();
        let mut nrm_bytes = Vec::new();
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, 1.0],
                [
                    [-0.5, 0.0, 0.5],
                    [0.5, 0.0, 0.5],
                    [0.5, 1.0, 0.5],
                    [-0.5, 1.0, 0.5],
                ],
            ),
            (
                [0.0, 0.0, -1.0],
                [
                    [0.5, 0.0, -0.5],
                    [-0.5, 0.0, -0.5],
                    [-0.5, 1.0, -0.5],
                    [0.5, 1.0, -0.5],
                ],
            ),
            (
                [1.0, 0.0, 0.0],
                [
                    [0.5, 0.0, 0.5],
                    [0.5, 0.0, -0.5],
                    [0.5, 1.0, -0.5],
                    [0.5, 1.0, 0.5],
                ],
            ),
            (
                [-1.0, 0.0, 0.0],
                [
                    [-0.5, 0.0, -0.5],
                    [-0.5, 0.0, 0.5],
                    [-0.5, 1.0, 0.5],
                    [-0.5, 1.0, -0.5],
                ],
            ),
            (
                [0.0, 1.0, 0.0],
                [
                    [-0.5, 1.0, 0.5],
                    [0.5, 1.0, 0.5],
                    [0.5, 1.0, -0.5],
                    [-0.5, 1.0, -0.5],
                ],
            ),
            (
                [0.0, -1.0, 0.0],
                [
                    [-0.5, 0.0, -0.5],
                    [0.5, 0.0, -0.5],
                    [0.5, 0.0, 0.5],
                    [-0.5, 0.0, 0.5],
                ],
            ),
        ];
        let mut idx_bytes = Vec::new();
        for (fi, (n, pts)) in faces.iter().enumerate() {
            for p in pts {
                for c in p {
                    pos_bytes.extend_from_slice(&c.to_le_bytes());
                }
                for c in n {
                    nrm_bytes.extend_from_slice(&c.to_le_bytes());
                }
            }
            let base = (fi * 4) as u16;
            for i in [0u16, 1, 2, 0, 2, 3] {
                idx_bytes.extend_from_slice(&(base + i).to_le_bytes());
            }
        }
        let pos_off = 0usize;
        let nrm_off = pos_bytes.len();
        let idx_off = nrm_off + nrm_bytes.len();
        let mut bin = Vec::new();
        bin.extend_from_slice(&pos_bytes);
        bin.extend_from_slice(&nrm_bytes);
        bin.extend_from_slice(&idx_bytes);
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let doc = serde_json::json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "box", "mesh": 0}],
            "meshes": [{"name": "box", "primitives": [{
                "attributes": {"POSITION": 0, "NORMAL": 1},
                "indices": 2,
                "material": 0
            }]}],
            "materials": [{
                "name": "Steel Frame",
                "pbrMetallicRoughness": {"baseColorFactor": [0.5, 0.5, 0.5, 1.0], "metallicFactor": 0.8, "roughnessFactor": 0.4}
            }],
            "bufferViews": [
                {"buffer": 0, "byteOffset": pos_off, "byteLength": pos_bytes.len(), "target": 34962},
                {"buffer": 0, "byteOffset": nrm_off, "byteLength": nrm_bytes.len(), "target": 34962},
                {"buffer": 0, "byteOffset": idx_off, "byteLength": idx_bytes.len(), "target": 34963}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 24, "type": "VEC3", "min": [-0.5, 0.0, -0.5], "max": [0.5, 1.0, 0.5]},
                {"bufferView": 1, "componentType": 5126, "count": 24, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5123, "count": 36, "type": "SCALAR"}
            ],
            "buffers": [{"byteLength": bin.len()}]
        });
        let mut jbytes = serde_json::to_vec(&doc).expect("json");
        while !jbytes.len().is_multiple_of(4) {
            jbytes.push(b' ');
        }
        let total = 12 + 8 + jbytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(jbytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&jbytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        fs::write(&glb_path, &glb).expect("write glb");

        let mut shared_pbr = HashMap::new();
        shared_pbr.insert(
            "bare-steel".to_string(),
            PbrFamilySpec {
                diffuse_uri: "../shared_pbr/bare-steel-Diffuse.ktx2".to_string(),
                normal_uri: "../shared_pbr/bare-steel-nor_gl.ktx2".to_string(),
                arm_uri: "../shared_pbr/bare-steel-arm.ktx2".to_string(),
                metallic_factor: 1.0,
                normal_scale: 0.75,
                occlusion_strength: 0.75,
            },
        );
        let cfg = GlbOptConfig {
            shared_pbr,
            name_rules: vec![("steel".to_string(), "bare-steel".to_string())],
            ..Default::default()
        };
        let rep = optimize_glb_file(&glb_path, &cfg).expect("opt glb");
        assert_eq!(rep.verts_before, 24);
        assert!(
            (rep.verts_after_lod0 as f32 / rep.tris_after_lod0.max(1) as f32) <= 1.8,
            "expected verts/tris <= 1.8 while preserving 90 deg hard edges, got {}/{}",
            rep.verts_after_lod0,
            rep.tris_after_lod0
        );
        assert_eq!(rep.untextured_after, 0);

        // Verify gltf crate parses it cleanly with TANGENT, COLOR_0, and axis-aligned hard normals
        let glb_bytes = fs::read(&glb_path).expect("read");
        let parsed_glb = gltf::Glb::from_slice(&glb_bytes).expect("glb slice");
        let g = gltf::Gltf::from_slice(&parsed_glb.json).expect("gltf json");
        let prim = g
            .meshes()
            .next()
            .expect("mesh")
            .primitives()
            .next()
            .expect("prim");
        assert!(prim.get(&gltf::Semantic::Tangents).is_some());
        assert!(prim.get(&gltf::Semantic::Colors(0)).is_some());
        assert_eq!(
            prim.material().pbr_metallic_roughness().roughness_factor(),
            1.0
        );
        assert_eq!(
            prim.material().pbr_metallic_roughness().metallic_factor(),
            1.0
        );
        let nrm_acc = prim.get(&gltf::Semantic::Normals).expect("normals");
        let nrm_bv = nrm_acc.view().expect("nrm bv");
        let bin_data = parsed_glb.bin.as_deref().expect("bin");
        let base = nrm_bv.offset() + nrm_acc.offset();
        for i in 0..nrm_acc.count() {
            let off = base + i * 12;
            let nx = f32::from_le_bytes(bin_data[off..off + 4].try_into().expect("nx"));
            let ny = f32::from_le_bytes(bin_data[off + 4..off + 8].try_into().expect("ny"));
            let nz = f32::from_le_bytes(bin_data[off + 8..off + 12].try_into().expect("nz"));
            let max_axis = nx.abs().max(ny.abs()).max(nz.abs());
            assert!(
                max_axis > 0.999,
                "box normal {i} averaged into diagonal ({nx}, {ny}, {nz})"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn write_test_glb(path: &Path, doc: serde_json::Value, mut bin: Vec<u8>) {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let mut jbytes = serde_json::to_vec(&doc).expect("json");
        while !jbytes.len().is_multiple_of(4) {
            jbytes.push(b' ');
        }
        let total = 12 + 8 + jbytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(jbytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&jbytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        fs::write(path, &glb).expect("write glb");
    }

    #[test]
    fn optimize_glb_preserves_skinned_mat4_inverse_bind_matrices() {
        let dir = std::env::temp_dir().join("art_baker_skin_mat4_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let glb_path = dir.join("skinned.glb");

        // 1 triangle with 2 joints + 2 MAT4 inverse bind matrices
        let positions = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let normals = [[0.0f32, 0.0, 1.0]; 3];
        let joints: [[u16; 4]; 3] = [[0, 0, 0, 0], [1, 0, 0, 0], [1, 0, 0, 0]];
        let weights = [[1.0f32, 0.0, 0.0, 0.0]; 3];
        let indices: [u16; 3] = [0, 1, 2];
        let ibm: [[f32; 16]; 2] = [
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -0.25, -1.25, 0.5, 1.0,
            ],
        ];

        let mut bin = Vec::new();
        let pos_off = bin.len();
        for p in &positions {
            for f in p {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let nrm_off = bin.len();
        for n in &normals {
            for f in n {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let jnt_off = bin.len();
        for j in &joints {
            for u in j {
                bin.extend_from_slice(&u.to_le_bytes());
            }
        }
        let wgt_off = bin.len();
        for w in &weights {
            for f in w {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let idx_off = bin.len();
        for i in &indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let ibm_off = bin.len();
        for m in &ibm {
            for f in m {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }

        let doc = serde_json::json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0, 2]}],
            "nodes": [
                {"name": "root", "translation": [0.0, 0.0, 0.0], "children": [1]},
                {"name": "head", "translation": [0.25, 1.25, -0.5]},
                {"name": "char", "mesh": 0, "skin": 0}
            ],
            "skins": [{"joints": [0, 1], "skeleton": 0, "inverseBindMatrices": 5}],
            "meshes": [{"name": "body", "primitives": [{
                "attributes": {"POSITION": 0, "NORMAL": 1, "JOINTS_0": 2, "WEIGHTS_0": 3},
                "indices": 4,
                "material": 0
            }]}],
            "materials": [{"name": "Cloth", "pbrMetallicRoughness": {"baseColorFactor": [0.8, 0.8, 0.8, 1.0], "roughnessFactor": 0.8}}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": pos_off, "byteLength": 36},
                {"buffer": 0, "byteOffset": nrm_off, "byteLength": 36},
                {"buffer": 0, "byteOffset": jnt_off, "byteLength": 24},
                {"buffer": 0, "byteOffset": wgt_off, "byteLength": 48},
                {"buffer": 0, "byteOffset": idx_off, "byteLength": 6},
                {"buffer": 0, "byteOffset": ibm_off, "byteLength": 128}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0]},
                {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5123, "count": 3, "type": "VEC4"},
                {"bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4"},
                {"bufferView": 4, "componentType": 5123, "count": 3, "type": "SCALAR"},
                {"bufferView": 5, "componentType": 5126, "count": 2, "type": "MAT4"}
            ],
            "buffers": [{"byteLength": bin.len()}]
        });
        write_test_glb(&glb_path, doc, bin);

        let cfg = GlbOptConfig::default();
        optimize_glb_file(&glb_path, &cfg).expect("opt 1");
        optimize_glb_file(&glb_path, &cfg).expect("opt 2");

        let raw_glb = fs::read(&glb_path).expect("read");
        let parsed = gltf::Glb::from_slice(&raw_glb).expect("glb");
        let g = gltf::Gltf::from_slice(&parsed.json).expect("gltf");
        let gdoc = g.document;
        let skin = gdoc.skins().next().expect("skin");
        let ibm_acc = skin.inverse_bind_matrices().expect("ibm");
        let bv = ibm_acc.view().expect("bv");
        let bin_data = parsed.bin.as_deref().expect("bin");
        let off = bv.offset() + ibm_acc.offset();
        for (ji, expected) in ibm.iter().enumerate() {
            let start = off + ji * 64;
            let got: Vec<f32> = (0..16)
                .map(|k| {
                    f32::from_le_bytes(
                        bin_data[start + k * 4..start + k * 4 + 4]
                            .try_into()
                            .expect("4b"),
                    )
                })
                .collect();
            assert_eq!(got.as_slice(), expected, "joint {ji} IBM corrupted");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn optimize_glb_multi_mesh_lods_is_idempotent_and_in_bounds() {
        let dir = std::env::temp_dir().join("art_baker_multimesh_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let glb_path = dir.join("multi.glb");

        // Build a sphere/grid with 10x8 quads = 160 tris per mesh so LOD1 & LOD2 are generated
        let mut pos_bytes = Vec::new();
        let mut nrm_bytes = Vec::new();
        let mut idx_bytes = Vec::new();
        let nx = 10usize;
        let ny = 8usize;
        for j in 0..=ny {
            for i in 0..=nx {
                let x = i as f32 * 0.1;
                let y = j as f32 * 0.1;
                let z = ((x * 3.0).sin() * (y * 3.0).cos()) * 0.05;
                for c in [x, y, z] {
                    pos_bytes.extend_from_slice(&c.to_le_bytes());
                }
                for c in [0.0f32, 0.0, 1.0] {
                    nrm_bytes.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
        for j in 0..ny {
            for i in 0..nx {
                let a = (j * (nx + 1) + i) as u16;
                let b = a + 1;
                let c = a + (nx + 1) as u16;
                let d = c + 1;
                for v in [a, b, d, a, d, c] {
                    idx_bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        let vcount = (nx + 1) * (ny + 1);
        let icount = nx * ny * 6;
        let mut bin = Vec::new();
        bin.extend_from_slice(&pos_bytes);
        let nrm_off = bin.len();
        bin.extend_from_slice(&nrm_bytes);
        let idx_off = bin.len();
        bin.extend_from_slice(&idx_bytes);

        let doc = serde_json::json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0, 1, 2]}],
            "nodes": [
                {"name": "variant_a", "mesh": 0},
                {"name": "variant_b", "mesh": 1},
                {"name": "variant_c", "mesh": 2}
            ],
            "meshes": [
                {"name": "variant_a", "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "material": 0}]},
                {"name": "variant_b", "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "material": 0}]},
                {"name": "variant_c", "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "material": 0}]}
            ],
            "materials": [{"name": "Mat", "pbrMetallicRoughness": {"baseColorFactor": [0.6, 0.6, 0.6, 1.0], "roughnessFactor": 0.7}}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": pos_bytes.len()},
                {"buffer": 0, "byteOffset": nrm_off, "byteLength": nrm_bytes.len()},
                {"buffer": 0, "byteOffset": idx_off, "byteLength": idx_bytes.len()}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": vcount, "type": "VEC3", "min": [0.0, 0.0, -0.1], "max": [1.0, 0.8, 0.1]},
                {"bufferView": 1, "componentType": 5126, "count": vcount, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5123, "count": icount, "type": "SCALAR"}
            ],
            "buffers": [{"byteLength": bin.len()}]
        });
        write_test_glb(&glb_path, doc, bin);

        let cfg = GlbOptConfig::default();
        optimize_glb_file(&glb_path, &cfg).expect("pass 1");
        optimize_glb_file(&glb_path, &cfg).expect("pass 2");

        let raw_glb = fs::read(&glb_path).expect("read");
        let parsed = gltf::Glb::from_slice(&raw_glb).expect("glb");
        let g = gltf::Gltf::from_slice(&parsed.json).expect("gltf validate");
        let mesh_count = g.meshes().count();
        assert_eq!(mesh_count, 9, "3 variants * 3 LODs");
        let node_meshes: Vec<usize> = g
            .nodes()
            .map(|n| n.mesh().expect("node mesh").index())
            .collect();
        assert_eq!(node_meshes, vec![0, 3, 6]);
        let _ = fs::remove_dir_all(&dir);
    }
}
