//! Render adapter enumeration and `WGPU_ADAPTER_NAME` diagnostics.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use bevy::render::renderer::{RenderAdapterInfo, RenderInstance};
use bevy::render::settings::{Backends, Dx12Compiler, WgpuFeatures, WgpuSettings};
use rustc_hash::FxHashMap;
use sandbox_world::{
    PsoDriverCacheKey, PsoDriverManifest, PsoInvalidationOutcome, PsoManifestValidation,
    pso_soak_v53::{PSO_BACKEND_DX12, PSO_BACKEND_METAL, PSO_BACKEND_VULKAN, PSO_MANIFEST_VERSION},
    validate_or_invalidate_driver_pso_manifest,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

/// Schema version for cross-driver DX12/Vulkan BLAKE3 shader & pipeline warm-cache manifests.
pub const PSO_WARM_CACHE_SCHEMA_VERSION: u32 = 1;

/// One BLAKE3-fingerprinted shader/pipeline unit in [`PsoWarmCacheManifest`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsoWarmCacheEntry {
    pub pipeline_key: String,
    pub shader_rel_path: String,
    pub source_bytes: u64,
    pub blake3_hex: String,
}

/// Deterministic cross-driver (`Dx12` / `Vulkan`) PSO & WESL shader warm-cache manifest persisted
/// strictly under `<workspace>/local/cache/pso_warm_cache/` (`CRATE_LOCAL_DIRS = 0`!).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsoWarmCacheManifest {
    pub schema_version: u32,
    pub adapter_name: String,
    pub backend: String,
    pub compiler_signature: String,
    pub combined_blake3_hex: String,
    pub entries: Vec<PsoWarmCacheEntry>,
    pub warm_reload_hits: u64,
}

/// Live Bevy resource tracking startup PSO warm-cache persistence, driver-keyed invalidation,
/// and warm-hit reload status (`0` stale-blob reuse across driver/device/backend/shader updates).
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct PsoWarmCacheState {
    pub cache_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub driver_manifest_path: PathBuf,
    pub warm_cache_hit: bool,
    pub manifest: PsoWarmCacheManifest,
    pub driver_invalidation: PsoInvalidationOutcome,
}

/// Canonical workspace-root PSO warm-cache directory (`<repo_root>/local/cache/pso_warm_cache`).
/// Anchored from `CARGO_MANIFEST_DIR/../..` so `crates/*/local` is NEVER created (`CRATE_LOCAL_DIRS = 0`).
pub fn resolve_workspace_pso_warm_cache_dir() -> PathBuf {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::path::absolute(repo_root.join("local/cache/pso_warm_cache")).unwrap_or_else(|_| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/cache/pso_warm_cache")
    })
}

fn sanitize_driver_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(40));
    let mut prev_sep = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "default_gpu".to_string()
    } else {
        out
    }
}

const CANONICAL_PSO_SHADERS: &[(&str, &str)] = &[
    ("crowd_vat_instanced_pbr", "assets/shaders/crowd_vat.wesl"),
    (
        "ogc_xpbd_cloth_compute",
        "assets/shaders/ogc_cloth_xpbd.wesl",
    ),
    (
        "ogc_garment_skinned_pbr",
        "crates/bevy_client/src/assembly_view/inhabited/ogc_garment.wesl",
    ),
    ("cinema_sight_post_pbr", "assets/shaders/cinema_sight.wesl"),
];

const BUILTIN_PSO_SIGNATURES: &[(&str, &str)] = &[
    (
        "q013_sku_atlas_1draw_pbr",
        "bevy_0.20_standard_pbr_bc7_bc5_ktx2_v52",
    ),
    (
        "cc0_v32_skinned_72j_morph42",
        "bevy_0.20_skinned_72j_morph42_facs24_v52",
    ),
];

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PsoWarmSyncMetrics {
    shader_files_hashed: u64,
    manifest_files_written: u64,
    used_in_process_memo: bool,
    used_disk_short_circuit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct FileMetaStamp {
    bytes: u64,
    modified_unix_ns: u128,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PersistedShaderFileStamp {
    pipeline_key: String,
    shader_rel_path: String,
    stamp: FileMetaStamp,
    blake3_hex: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PersistedWarmStampSidecar {
    schema_version: u32,
    driver_signature: String,
    compiler_signature: String,
    driver_build_hash: u64,
    shader_tree_blake3: [u8; 32],
    shader_files: Vec<PersistedShaderFileStamp>,
}

#[derive(Clone, Debug)]
struct MemoizedShaderDigest {
    stamp: FileMetaStamp,
    blake3_hex: String,
}

#[derive(Clone, Debug)]
struct WarmManifestMemoEntry {
    adapter_name: String,
    vendor_id: u32,
    device_id: u32,
    driver_signature: String,
    backend: String,
    compiler_signature: String,
    manifest_stamp: FileMetaStamp,
    driver_manifest_stamp: FileMetaStamp,
    shader_stamps: Vec<(PathBuf, Option<FileMetaStamp>)>,
    manifest: PsoWarmCacheManifest,
    driver_manifest: PsoDriverManifest,
}

fn file_meta_stamp(path: &Path) -> Option<FileMetaStamp> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified_unix_ns = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(FileMetaStamp {
        bytes: meta.len(),
        modified_unix_ns,
    })
}

fn shader_digest_memo() -> &'static parking_lot::Mutex<FxHashMap<PathBuf, MemoizedShaderDigest>> {
    static MEMO: OnceLock<parking_lot::Mutex<FxHashMap<PathBuf, MemoizedShaderDigest>>> =
        OnceLock::new();
    MEMO.get_or_init(|| parking_lot::Mutex::new(FxHashMap::default()))
}

fn warm_manifest_memo() -> &'static parking_lot::Mutex<FxHashMap<PathBuf, WarmManifestMemoEntry>> {
    static MEMO: OnceLock<parking_lot::Mutex<FxHashMap<PathBuf, WarmManifestMemoEntry>>> =
        OnceLock::new();
    MEMO.get_or_init(|| parking_lot::Mutex::new(FxHashMap::default()))
}

fn builtin_pso_entries() -> &'static [PsoWarmCacheEntry] {
    static BUILTINS: OnceLock<Vec<PsoWarmCacheEntry>> = OnceLock::new();
    BUILTINS.get_or_init(|| {
        BUILTIN_PSO_SIGNATURES
            .iter()
            .map(|&(key, tag)| PsoWarmCacheEntry {
                pipeline_key: key.to_string(),
                shader_rel_path: format!("builtin://{key}"),
                source_bytes: tag.len() as u64,
                blake3_hex: blake3::hash(tag.as_bytes()).to_hex().to_string(),
            })
            .collect()
    })
}

fn current_repo_shader_stamps(repo_root: &Path) -> Vec<(PathBuf, Option<FileMetaStamp>)> {
    CANONICAL_PSO_SHADERS
        .iter()
        .map(|&(_, rel)| {
            let full = repo_root.join(rel);
            let stamp = file_meta_stamp(&full);
            (full, stamp)
        })
        .collect()
}

fn collect_pso_shader_entries_with_stamps(
    repo_root: &Path,
    persisted: Option<&PersistedWarmStampSidecar>,
) -> (
    Vec<PsoWarmCacheEntry>,
    Vec<PersistedShaderFileStamp>,
    Vec<(PathBuf, Option<FileMetaStamp>)>,
    u64,
) {
    let mut entries =
        Vec::with_capacity(CANONICAL_PSO_SHADERS.len() + BUILTIN_PSO_SIGNATURES.len());
    let mut file_stamps = Vec::with_capacity(CANONICAL_PSO_SHADERS.len());
    let mut raw_stamps = Vec::with_capacity(CANONICAL_PSO_SHADERS.len());
    let mut hashed_files = 0_u64;

    for &(pipeline_key, rel) in CANONICAL_PSO_SHADERS {
        let full = repo_root.join(rel);
        let live_stamp = file_meta_stamp(&full);
        raw_stamps.push((full.clone(), live_stamp));

        if let Some(stamp) = live_stamp {
            let cached_hex = {
                let memo = shader_digest_memo().lock();
                memo.get(&full)
                    .filter(|m| m.stamp == stamp)
                    .map(|m| m.blake3_hex.clone())
            }
            .or_else(|| {
                let hit = persisted.and_then(|sidecar| {
                    sidecar.shader_files.iter().find(|s| {
                        s.pipeline_key == pipeline_key
                            && s.shader_rel_path == rel
                            && s.stamp == stamp
                    })
                })?;
                shader_digest_memo().lock().insert(
                    full.clone(),
                    MemoizedShaderDigest {
                        stamp,
                        blake3_hex: hit.blake3_hex.clone(),
                    },
                );
                Some(hit.blake3_hex.clone())
            });

            if let Some(digest) = cached_hex {
                file_stamps.push(PersistedShaderFileStamp {
                    pipeline_key: pipeline_key.to_string(),
                    shader_rel_path: rel.to_string(),
                    stamp,
                    blake3_hex: digest.clone(),
                });
                entries.push(PsoWarmCacheEntry {
                    pipeline_key: pipeline_key.to_string(),
                    shader_rel_path: rel.to_string(),
                    source_bytes: stamp.bytes,
                    blake3_hex: digest,
                });
                continue;
            }
        }

        if let Ok(bytes) = std::fs::read(&full) {
            hashed_files += 1;
            let digest = blake3::hash(&bytes).to_hex().to_string();
            let source_bytes = bytes.len() as u64;
            if let Some(stamp) = live_stamp {
                shader_digest_memo().lock().insert(
                    full,
                    MemoizedShaderDigest {
                        stamp,
                        blake3_hex: digest.clone(),
                    },
                );
                file_stamps.push(PersistedShaderFileStamp {
                    pipeline_key: pipeline_key.to_string(),
                    shader_rel_path: rel.to_string(),
                    stamp,
                    blake3_hex: digest.clone(),
                });
            }
            entries.push(PsoWarmCacheEntry {
                pipeline_key: pipeline_key.to_string(),
                shader_rel_path: rel.to_string(),
                source_bytes,
                blake3_hex: digest,
            });
        }
    }

    entries.extend_from_slice(builtin_pso_entries());
    (entries, file_stamps, raw_stamps, hashed_files)
}

/// Collect and BLAKE3-hash the canonical Bevy 0.20 `.wesl` pipeline shaders (`crowd_vat.wesl`,
/// `ogc_cloth_xpbd.wesl`, `ogc_garment.wesl`, `cinema_sight.wesl`) under `<repo_root>`, reusing
/// metadata-verified `(bytes, modified_unix_ns)` digests when shader files are unchanged.
pub fn collect_canonical_pso_shader_entries(repo_root: &Path) -> Vec<PsoWarmCacheEntry> {
    collect_pso_shader_entries_with_stamps(repo_root, None).0
}

fn derive_driver_build_hash(driver_signature: &str, compiler_signature: &str) -> u64 {
    let mut h = blake3::Hasher::new();
    h.update(b"sl_driver_build_v53:");
    h.update(driver_signature.as_bytes());
    h.update(b"|");
    h.update(compiler_signature.as_bytes());
    let bytes = h.finalize();
    u64::from_le_bytes([
        bytes.as_bytes()[0],
        bytes.as_bytes()[1],
        bytes.as_bytes()[2],
        bytes.as_bytes()[3],
        bytes.as_bytes()[4],
        bytes.as_bytes()[5],
        bytes.as_bytes()[6],
        bytes.as_bytes()[7],
    ])
}

fn backend_tag_from_name(backend: &str) -> u8 {
    let low = backend.to_ascii_lowercase();
    if low.contains("dx12") {
        PSO_BACKEND_DX12
    } else if low.contains("metal") {
        PSO_BACKEND_METAL
    } else {
        PSO_BACKEND_VULKAN
    }
}

/// Persist or reload a deterministic cross-driver (`Dx12` / `Vulkan`) PSO warm-cache manifest
/// inside `cache_dir`, coupled with `v53` [`PsoDriverCacheKey`] validation & automatic stale-driver
/// invalidation (`stale_blob_reuse == 0`).
pub fn sync_or_persist_pso_warm_cache_in_dir(
    cache_dir: &Path,
    repo_root: &Path,
    adapter_name: &str,
    backend: &str,
    compiler_signature: &str,
) -> std::io::Result<PsoWarmCacheState> {
    let vendor_id = if is_amd_radeon_name(adapter_name) {
        0x1002
    } else if adapter_name.to_ascii_lowercase().contains("nvidia")
        || adapter_name.to_ascii_lowercase().contains("rtx")
    {
        0x10DE
    } else {
        0x8086
    };
    let dev_digest = blake3::hash(adapter_name.as_bytes());
    let device_id = u32::from_le_bytes([
        dev_digest.as_bytes()[0],
        dev_digest.as_bytes()[1],
        dev_digest.as_bytes()[2],
        dev_digest.as_bytes()[3],
    ]);
    sync_or_persist_pso_warm_cache_with_driver_key_in_dir(
        cache_dir,
        repo_root,
        adapter_name,
        vendor_id,
        device_id,
        adapter_name,
        backend,
        compiler_signature,
    )
}

/// Full hardware-keyed (`vendor_id`, `device_id`, `driver_info`, `backend`, WESL shader tree)
/// PSO warm-cache validator & persister (`<repo>/local/cache/pso_warm_cache/`, `CRATE_LOCAL_DIRS = 0`).
#[allow(clippy::too_many_arguments)]
pub fn sync_or_persist_pso_warm_cache_with_driver_key_in_dir(
    cache_dir: &Path,
    repo_root: &Path,
    adapter_name: &str,
    vendor_id: u32,
    device_id: u32,
    driver_signature: &str,
    backend: &str,
    compiler_signature: &str,
) -> std::io::Result<PsoWarmCacheState> {
    sync_or_persist_pso_warm_cache_with_metrics(
        cache_dir,
        repo_root,
        adapter_name,
        vendor_id,
        device_id,
        driver_signature,
        backend,
        compiler_signature,
    )
    .map(|(state, _)| state)
}

#[allow(clippy::too_many_arguments)]
fn sync_or_persist_pso_warm_cache_with_metrics(
    cache_dir: &Path,
    repo_root: &Path,
    adapter_name: &str,
    vendor_id: u32,
    device_id: u32,
    driver_signature: &str,
    backend: &str,
    compiler_signature: &str,
) -> std::io::Result<(PsoWarmCacheState, PsoWarmSyncMetrics)> {
    // Guardrail: refuse to write inside any `crates/*/local` path (`CRATE_LOCAL_DIRS = 0`).
    let norm = cache_dir.to_string_lossy().replace('\\', "/");
    if norm.contains("/crates/") && norm.contains("/local") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "PSO warm cache must not write under crates/*/local: {}",
                cache_dir.display()
            ),
        ));
    }
    let slug_back = sanitize_driver_slug(backend);
    let slug_adap = sanitize_driver_slug(adapter_name);
    let driver_manifest_path =
        cache_dir.join(format!("pso_driver_manifest_{slug_back}_{slug_adap}.json"));
    let manifest_path = cache_dir.join(format!("pso_warm_{slug_back}_{slug_adap}.json"));
    let stamp_sidecar_path = cache_dir.join(format!("pso_warm_stamp_{slug_back}_{slug_adap}.json"));

    // Fast Path 1 (In-Process Memo): if manifests and `.wesl` shader metadata stamps are
    // unchanged and hardware/driver/compiler keys match, short-circuit with zero file reads,
    // zero JSON parses, zero BLAKE3 hashing, and zero disk writes.
    if let (Some(m_stamp), Some(d_stamp)) = (
        file_meta_stamp(&manifest_path),
        file_meta_stamp(&driver_manifest_path),
    ) {
        let live_shader_stamps = current_repo_shader_stamps(repo_root);
        let mut memo_guard = warm_manifest_memo().lock();
        if let Some(memo) = memo_guard.get_mut(&manifest_path)
            && memo.manifest_stamp == m_stamp
            && memo.driver_manifest_stamp == d_stamp
            && memo.adapter_name == adapter_name
            && memo.vendor_id == vendor_id
            && memo.device_id == device_id
            && memo.driver_signature == driver_signature
            && memo.backend == backend
            && memo.compiler_signature == compiler_signature
            && memo.shader_stamps == live_shader_stamps
        {
            memo.manifest.warm_reload_hits = memo.manifest.warm_reload_hits.saturating_add(1);
            let reused_blobs = memo.driver_manifest.entries.len();
            let rebuild_counter = memo.driver_manifest.rebuild_counter;
            let manifest = memo.manifest.clone();
            let driver_manifest = memo.driver_manifest.clone();
            let state = PsoWarmCacheState {
                cache_dir: cache_dir.to_path_buf(),
                manifest_path,
                driver_manifest_path,
                warm_cache_hit: true,
                manifest,
                driver_invalidation: PsoInvalidationOutcome {
                    validation: PsoManifestValidation::WarmHitReused,
                    reused_blobs,
                    stale_blobs_discarded: 0,
                    rebuilt_blobs: 0,
                    stale_blob_reuse: 0,
                    rebuild_counter,
                    manifest: driver_manifest,
                },
            };
            let metrics = PsoWarmSyncMetrics {
                shader_files_hashed: 0,
                manifest_files_written: 0,
                used_in_process_memo: true,
                used_disk_short_circuit: false,
            };
            return Ok((state, metrics));
        }
    }

    if !cache_dir.is_dir() {
        std::fs::create_dir_all(cache_dir)?;
    }

    let persisted_sidecar: Option<PersistedWarmStampSidecar> =
        std::fs::read_to_string(&stamp_sidecar_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedWarmStampSidecar>(&raw).ok())
            .filter(|s| s.schema_version == PSO_WARM_CACHE_SCHEMA_VERSION);
    let existing: Option<PsoWarmCacheManifest> = std::fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<PsoWarmCacheManifest>(&raw).ok());
    let stored_driver_manifest: Option<PsoDriverManifest> =
        match std::fs::read_to_string(&driver_manifest_path) {
            Ok(raw) => Some(serde_json::from_str::<PsoDriverManifest>(&raw).unwrap_or(
                PsoDriverManifest {
                    manifest_version: 0,
                    key: PsoDriverCacheKey::default(),
                    key_digest: [0_u8; 32],
                    entries: Vec::new(),
                    rebuild_counter: 0,
                },
            )),
            Err(_) => None,
        };

    let (entries, shader_file_stamps, raw_shader_stamps, shader_files_hashed) =
        collect_pso_shader_entries_with_stamps(repo_root, persisted_sidecar.as_ref());
    let pipeline_labels: Vec<&str> = entries.iter().map(|e| e.pipeline_key.as_str()).collect();
    let backend_tag = backend_tag_from_name(backend);

    // Fast Path 2 (Cross-Process Warm Startup Short-Circuit): when the persisted manifest,
    // driver manifest, and metadata-verified shader stamps already match on disk, skip
    // `combined_blake3_hex` / `shader_tree_blake3` re-hashing and skip rewriting any JSON files.
    if let (Some(prev), Some(stored_drv), Some(sidecar)) = (
        existing.as_ref(),
        stored_driver_manifest.as_ref(),
        persisted_sidecar.as_ref(),
    ) && prev.schema_version == PSO_WARM_CACHE_SCHEMA_VERSION
        && prev.adapter_name == adapter_name
        && prev.backend == backend
        && prev.compiler_signature == compiler_signature
        && prev.entries == entries
        && sidecar.driver_signature == driver_signature
        && sidecar.compiler_signature == compiler_signature
        && sidecar.shader_files == shader_file_stamps
        && stored_drv.manifest_version == PSO_MANIFEST_VERSION
        && stored_drv.key.vendor_id == vendor_id
        && stored_drv.key.device_id == device_id
        && stored_drv.key.backend_tag == backend_tag
        && stored_drv.key.driver_build_hash == sidecar.driver_build_hash
        && stored_drv.key.shader_tree_blake3 == sidecar.shader_tree_blake3
    {
        let driver_invalidation = validate_or_invalidate_driver_pso_manifest(
            Some(stored_drv),
            &stored_drv.key,
            &pipeline_labels,
        );
        if driver_invalidation.validation == PsoManifestValidation::WarmHitReused
            && driver_invalidation.rebuilt_blobs == 0
        {
            let mut manifest = prev.clone();
            manifest.warm_reload_hits = prev.warm_reload_hits.saturating_add(1);
            if let (Some(m_stamp), Some(d_stamp)) = (
                file_meta_stamp(&manifest_path),
                file_meta_stamp(&driver_manifest_path),
            ) {
                warm_manifest_memo().lock().insert(
                    manifest_path.clone(),
                    WarmManifestMemoEntry {
                        adapter_name: adapter_name.to_string(),
                        vendor_id,
                        device_id,
                        driver_signature: driver_signature.to_string(),
                        backend: backend.to_string(),
                        compiler_signature: compiler_signature.to_string(),
                        manifest_stamp: m_stamp,
                        driver_manifest_stamp: d_stamp,
                        shader_stamps: raw_shader_stamps,
                        manifest: manifest.clone(),
                        driver_manifest: driver_invalidation.manifest.clone(),
                    },
                );
            }
            let state = PsoWarmCacheState {
                cache_dir: cache_dir.to_path_buf(),
                manifest_path,
                driver_manifest_path,
                warm_cache_hit: true,
                manifest,
                driver_invalidation,
            };
            let metrics = PsoWarmSyncMetrics {
                shader_files_hashed,
                manifest_files_written: 0,
                used_in_process_memo: false,
                used_disk_short_circuit: true,
            };
            return Ok((state, metrics));
        }
    }

    let mut combined_hasher = blake3::Hasher::new();
    combined_hasher.update(b"sl_pso_warm_v1:");
    combined_hasher.update(adapter_name.as_bytes());
    combined_hasher.update(b"|");
    combined_hasher.update(backend.as_bytes());
    combined_hasher.update(b"|");
    combined_hasher.update(compiler_signature.as_bytes());
    for e in &entries {
        combined_hasher.update(b"|");
        combined_hasher.update(e.pipeline_key.as_bytes());
        combined_hasher.update(b"=");
        combined_hasher.update(e.blake3_hex.as_bytes());
    }
    let combined_blake3_hex = combined_hasher.finalize().to_hex().to_string();

    let shader_pairs: Vec<(&str, &str)> = entries
        .iter()
        .map(|e| (e.shader_rel_path.as_str(), e.blake3_hex.as_str()))
        .collect();
    let driver_build_hash = derive_driver_build_hash(driver_signature, compiler_signature);
    let shader_tree_blake3 = PsoDriverCacheKey::hash_shader_tree(&shader_pairs);
    let live_driver_key = PsoDriverCacheKey {
        vendor_id,
        device_id,
        driver_build_hash,
        backend_tag,
        shader_tree_blake3,
    };

    let mut manifest_files_written = 0_u64;
    let driver_invalidation = validate_or_invalidate_driver_pso_manifest(
        stored_driver_manifest.as_ref(),
        &live_driver_key,
        &pipeline_labels,
    );
    if stored_driver_manifest.as_ref() != Some(&driver_invalidation.manifest) {
        let serialized_drv = serde_json::to_string_pretty(&driver_invalidation.manifest)
            .map_err(std::io::Error::other)?;
        let drv_tmp = driver_manifest_path.with_extension("json.tmp");
        std::fs::write(&drv_tmp, serialized_drv.as_bytes())?;
        std::fs::rename(&drv_tmp, &driver_manifest_path)?;
        manifest_files_written += 1;
    }

    let (warm_cache_hit, warm_reload_hits) = match existing {
        Some(prev)
            if prev.schema_version == PSO_WARM_CACHE_SCHEMA_VERSION
                && prev.combined_blake3_hex == combined_blake3_hex
                && !driver_invalidation.validation.is_invalidation() =>
        {
            (true, prev.warm_reload_hits.saturating_add(1))
        }
        _ => (false, 0),
    };

    let manifest = PsoWarmCacheManifest {
        schema_version: PSO_WARM_CACHE_SCHEMA_VERSION,
        adapter_name: adapter_name.to_string(),
        backend: backend.to_string(),
        compiler_signature: compiler_signature.to_string(),
        combined_blake3_hex,
        entries,
        warm_reload_hits,
    };
    let serialized = serde_json::to_string_pretty(&manifest).map_err(std::io::Error::other)?;
    let tmp_path = manifest_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, serialized.as_bytes())?;
    std::fs::rename(&tmp_path, &manifest_path)?;
    manifest_files_written += 1;

    let sidecar = PersistedWarmStampSidecar {
        schema_version: PSO_WARM_CACHE_SCHEMA_VERSION,
        driver_signature: driver_signature.to_string(),
        compiler_signature: compiler_signature.to_string(),
        driver_build_hash,
        shader_tree_blake3,
        shader_files: shader_file_stamps,
    };
    if let Ok(serialized_sidecar) = serde_json::to_string(&sidecar) {
        let sidecar_tmp = stamp_sidecar_path.with_extension("json.tmp");
        if std::fs::write(&sidecar_tmp, serialized_sidecar.as_bytes()).is_ok() {
            let _ = std::fs::rename(&sidecar_tmp, &stamp_sidecar_path);
        }
    }

    if let (Some(m_stamp), Some(d_stamp)) = (
        file_meta_stamp(&manifest_path),
        file_meta_stamp(&driver_manifest_path),
    ) {
        warm_manifest_memo().lock().insert(
            manifest_path.clone(),
            WarmManifestMemoEntry {
                adapter_name: adapter_name.to_string(),
                vendor_id,
                device_id,
                driver_signature: driver_signature.to_string(),
                backend: backend.to_string(),
                compiler_signature: compiler_signature.to_string(),
                manifest_stamp: m_stamp,
                driver_manifest_stamp: d_stamp,
                shader_stamps: raw_shader_stamps,
                manifest: manifest.clone(),
                driver_manifest: driver_invalidation.manifest.clone(),
            },
        );
    }

    let state = PsoWarmCacheState {
        cache_dir: cache_dir.to_path_buf(),
        manifest_path,
        driver_manifest_path,
        warm_cache_hit,
        manifest,
        driver_invalidation,
    };
    let metrics = PsoWarmSyncMetrics {
        shader_files_hashed,
        manifest_files_written,
        used_in_process_memo: false,
        used_disk_short_circuit: false,
    };
    Ok((state, metrics))
}

/// Returns `true` when `name` refers to an AMD Radeon / Radeon 8060S GPU adapter.
pub fn is_amd_radeon_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    (low.contains("amd") && low.contains("radeon")) || low.contains("8060s")
}

/// Determines whether `wgpu` should be locked to `Backends::DX12` on Windows.
/// Enforces DX12 when `--dx12` is passed, `WGPU_BACKEND=dx12` is set, or an AMD Radeon
/// adapter (`AMD Radeon(TM) 8060S Graphics`) is requested to prevent Windows Vulkan `26.11.2 LLPC` crashes.
pub fn should_prefer_dx12(requested_adapter: Option<&str>, dx12_flag: bool) -> bool {
    if dx12_flag {
        return true;
    }
    if std::env::var("WGPU_BACKEND")
        .ok()
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("dx12"))
    {
        return true;
    }
    cfg!(target_os = "windows")
        && requested_adapter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some_and(is_amd_radeon_name)
}

/// Searches candidate directories for a Windows `dxcompiler.dll` paired with `dxil.dll`
/// (required for signed DXIL SM 6.x shader compilation without Developer Mode).
pub(crate) fn find_signed_dxc_in_dirs<'a>(
    dirs: impl IntoIterator<Item = &'a Path>,
) -> Option<PathBuf> {
    for dir in dirs {
        let dxc = dir.join("dxcompiler.dll");
        let dxil = dir.join("dxil.dll");
        if dxc.is_file() && dxil.is_file() {
            return Some(dxc);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn probe_windows_dxc_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        candidates.push(parent.to_path_buf());
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path_var));
    }
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(root) = std::env::var_os(env_key) else {
            continue;
        };
        let kits = PathBuf::from(root).join("Windows Kits").join("10");
        let bin_dir = kits.join("bin");
        if let Ok(entries) = std::fs::read_dir(&bin_dir) {
            let mut versions: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            // Prefer the newest installed Windows SDK version first.
            versions.sort();
            versions.reverse();
            for ver in versions {
                candidates.push(ver.join("x64"));
            }
        }
        candidates.push(kits.join("Redist").join("D3D").join("x64"));
    }
    find_signed_dxc_in_dirs(candidates.iter().map(PathBuf::as_path))
}

#[cfg(target_os = "windows")]
fn discover_windows_dxc_path() -> Option<&'static Path> {
    static CACHED_WINDOWS_DXC_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    CACHED_WINDOWS_DXC_PATH
        .get_or_init(probe_windows_dxc_path)
        .as_deref()
}

#[cfg(not(target_os = "windows"))]
fn discover_windows_dxc_path() -> Option<&'static Path> {
    None
}

/// Resolves the DX12 HLSL compiler, preferring `WGPU_DX12_COMPILER`, then dynamically discovered
/// SM 6.x `dxcompiler.dll` (+ `dxil.dll`), and falling back to `Dx12Compiler::Fxc` only if absent.
///
/// Legacy FXC (SM 5.1) miscompiles Bevy 0.20's bindless `StandardMaterial` + `SKINNED` + multi-texture
/// terrain shaders on AMD Radeon 8060S (RDNA 3.5 DX12), causing black explorer silhouettes and stalled
/// black soil/shrub frames.
pub fn resolve_dx12_compiler() -> Dx12Compiler {
    if let Some(from_env) = Dx12Compiler::from_env() {
        return from_env;
    }
    if let Some(dxc_path) = discover_windows_dxc_path() {
        return Dx12Compiler::DynamicDxc {
            dxc_path: dxc_path.to_string_lossy().into_owned(),
        };
    }
    Dx12Compiler::Fxc
}

/// Returns `true` when the active DX12 shader compiler is legacy FXC (SM 5.1) rather than DXC (SM 6.x).
pub fn active_dx12_compiler_is_fxc() -> bool {
    if let Some(from_env) = Dx12Compiler::from_env() {
        return matches!(from_env, Dx12Compiler::Fxc);
    }
    discover_windows_dxc_path().is_none()
}

#[cfg(target_os = "windows")]
fn register_dxc_dll_directory(dxc_path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetDllDirectoryW(lp_path_name: *const u16) -> i32;
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut core::ffi::c_void;
    }
    let Some(dir) = dxc_path.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return;
    };
    let dxil = dir.join("dxil.dll");
    if !dxil.is_file() {
        return;
    }
    let dir_wide: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dxil_wide: Vec<u16> = dxil
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: Both slices are valid NUL-terminated UTF-16 strings for the duration of the calls.
    // Preloading the sibling `dxil.dll` and registering its directory ensures `dxcompiler.dll`'s
    // internal `LoadLibraryW("dxil.dll")` resolves the matching DXIL signer without requiring
    // the Windows SDK directory on `PATH`.
    unsafe {
        let _ = SetDllDirectoryW(dir_wide.as_ptr());
        let _ = LoadLibraryW(dxil_wide.as_ptr());
    }
}

#[cfg(not(target_os = "windows"))]
fn register_dxc_dll_directory(_dxc_path: &Path) {}

/// Builds `WgpuSettings` supporting clean switching between `NVIDIA GeForce RTX 4090` and
/// `AMD Radeon(TM) 8060S Graphics` (forcing `Backends::DX12` + SM 6.x DXC on AMD 8060S / `--dx12`).
pub fn configure_wgpu_settings(requested_adapter: Option<&str>, dx12_flag: bool) -> WgpuSettings {
    let mut settings = WgpuSettings::default();
    if let Some(name) = requested_adapter.map(str::trim).filter(|s| !s.is_empty()) {
        settings.adapter_name = Some(name.to_owned());
    }
    if should_prefer_dx12(requested_adapter, dx12_flag) {
        settings.backends = Some(Backends::DX12);
        let compiler = resolve_dx12_compiler();
        match &compiler {
            Dx12Compiler::DynamicDxc { dxc_path } => {
                register_dxc_dll_directory(Path::new(dxc_path));
            }
            Dx12Compiler::Fxc => {
                // When DXC is unavailable and legacy FXC (SM 5.1) must be used, disable bindless
                // texture arrays so RDNA 3.5 DX12 does not miscompile non-uniform texture indexing
                // into black skinned characters / materials.
                let fxc_unsafe = WgpuFeatures::TEXTURE_BINDING_ARRAY
                    | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING;
                settings.disabled_features = Some(
                    settings
                        .disabled_features
                        .map_or(fxc_unsafe, |existing| existing | fxc_unsafe),
                );
            }
            _ => {}
        }
        settings.dx12_shader_compiler = compiler;
    }
    settings
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterSummary {
    pub name: String,
    pub backend: String,
    pub device_type: String,
}

impl fmt::Display for AdapterSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}, {})", self.name, self.backend, self.device_type)
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct AdapterCatalog {
    pub available: Vec<AdapterSummary>,
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct AdapterCheckConfig {
    pub allow_fallback: bool,
}

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct AdapterDiagnostic {
    pub error: Option<String>,
    pub selected: Option<String>,
}

pub fn format_available_adapters(available: &[AdapterSummary]) -> String {
    if available.is_empty() {
        return "none".to_owned();
    }
    available
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Validates `requested` (`WGPU_ADAPTER_NAME`) against the enumerated adapter list.
/// Matches case-insensitive substrings just like `wgpu`'s adapter selector.
pub fn validate_requested_adapter(
    requested: Option<&str>,
    available: &[AdapterSummary],
    allow_fallback: bool,
) -> Result<Option<String>, String> {
    let Some(requested) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let needle = requested.to_lowercase();
    if let Some(matched) = available
        .iter()
        .find(|adapter| adapter.name.to_lowercase().contains(&needle))
    {
        return Ok(Some(matched.name.clone()));
    }
    let listed = format_available_adapters(available);
    if allow_fallback {
        Ok(Some(format!(
            "Requested WGPU_ADAPTER_NAME={requested:?} was not found among available adapters [{listed}]; falling back because --allow-adapter-fallback was passed."
        )))
    } else {
        Err(format!(
            "Requested WGPU_ADAPTER_NAME={requested:?} is unavailable. Available adapters: [{listed}]. Remove/update WGPU_ADAPTER_NAME or pass --allow-adapter-fallback."
        ))
    }
}

pub fn enumerate_from_instance(instance: &RenderInstance) -> Vec<AdapterSummary> {
    bevy::tasks::block_on(instance.enumerate_adapters(Backends::all()))
        .into_iter()
        .map(|adapter| {
            let info = adapter.get_info();
            AdapterSummary {
                name: info.name,
                backend: format!("{:?}", info.backend),
                device_type: format!("{:?}", info.device_type),
            }
        })
        .collect()
}

pub fn preflight_check(
    app: &App,
    requested: Option<&str>,
    allow_fallback: bool,
) -> Result<Option<String>, String> {
    if requested.map(str::trim).is_none_or(str::is_empty) {
        return Ok(None);
    }
    let available = if let Some(instance) = app.world().get_resource::<RenderInstance>() {
        enumerate_from_instance(instance)
    } else if let Some(catalog) = app.world().get_resource::<AdapterCatalog>() {
        catalog.available.clone()
    } else if let Some(active) = app.world().get_resource::<RenderAdapterInfo>() {
        vec![AdapterSummary {
            name: active.name.clone(),
            backend: format!("{:?}", active.backend),
            device_type: format!("{:?}", active.device_type),
        }]
    } else {
        Vec::new()
    };
    validate_requested_adapter(requested, &available, allow_fallback)
}

pub struct AdapterCheckPlugin {
    pub allow_fallback: bool,
    pub requested_adapter: Option<String>,
}

impl Default for AdapterCheckPlugin {
    fn default() -> Self {
        Self {
            allow_fallback: false,
            requested_adapter: std::env::var("WGPU_ADAPTER_NAME").ok(),
        }
    }
}

#[derive(Resource, Clone, Debug)]
struct RequestedAdapterName(Option<String>);

impl Plugin for AdapterCheckPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(AdapterCheckConfig {
            allow_fallback: self.allow_fallback,
        })
        .insert_resource(RequestedAdapterName(self.requested_adapter.clone()))
        .add_systems(Startup, verify_startup_adapter);
    }
}

fn verify_startup_adapter(
    mut commands: Commands,
    config: Res<AdapterCheckConfig>,
    requested: Res<RequestedAdapterName>,
    existing_warm_cache: Option<Res<PsoWarmCacheState>>,
    instance: Option<Res<RenderInstance>>,
    catalog: Option<Res<AdapterCatalog>>,
    active: Option<Res<RenderAdapterInfo>>,
    mut exit: MessageWriter<AppExit>,
) {
    let active_info = active.as_deref();
    if existing_warm_cache.is_none()
        && let Some(info) = active_info
    {
        let backend_str = format!("{:?}", info.backend);
        let compiler_sig = if backend_str.eq_ignore_ascii_case("Dx12") {
            if active_dx12_compiler_is_fxc() {
                "dx12_fxc_sm51"
            } else {
                "dx12_dxc_sm66_signed"
            }
        } else {
            "vulkan_spirv_1_3"
        };
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cache_dir = resolve_workspace_pso_warm_cache_dir();
        let driver_sig = format!("{}|{}|{}", info.name, info.driver, info.driver_info);
        if let Ok(warm_state) = sync_or_persist_pso_warm_cache_with_driver_key_in_dir(
            &cache_dir,
            &repo_root,
            &info.name,
            info.vendor,
            info.device,
            &driver_sig,
            &backend_str,
            compiler_sig,
        ) {
            commands.insert_resource(warm_state);
        }
    }
    if cfg!(target_os = "windows")
        && let Some(info) = active_info
        && is_amd_radeon_name(&info.name)
        && format!("{:?}", info.backend).eq_ignore_ascii_case("Vulkan")
    {
        eprintln!(
            "Warning: {} initialized on Vulkan; pass --dx12 or WGPU_BACKEND=dx12 to prevent Windows 26.11.2 LLPC compute crashes.",
            info.name
        );
    }
    if requested
        .0
        .as_deref()
        .map(str::trim)
        .is_none_or(str::is_empty)
    {
        let selected = active_info
            .map(|a| a.name.clone())
            .or_else(|| catalog.and_then(|c| c.available.first().map(|a| a.name.clone())));
        commands.insert_resource(AdapterDiagnostic {
            error: None,
            selected,
        });
        return;
    }
    let available = if let Some(instance) = instance {
        enumerate_from_instance(&instance)
    } else if let Some(catalog) = catalog {
        catalog.available.clone()
    } else if let Some(active) = active_info {
        vec![AdapterSummary {
            name: active.name.clone(),
            backend: format!("{:?}", active.backend),
            device_type: format!("{:?}", active.device_type),
        }]
    } else {
        Vec::new()
    };
    match validate_requested_adapter(requested.0.as_deref(), &available, config.allow_fallback) {
        Ok(Some(note)) => {
            if requested.0.as_deref().is_some_and(|req| {
                let needle = req.trim().to_lowercase();
                !available
                    .iter()
                    .any(|a| a.name.to_lowercase().contains(&needle))
            }) {
                eprintln!("Warning: {note}");
            }
            commands.insert_resource(AdapterDiagnostic {
                error: None,
                selected: Some(note),
            });
        }
        Ok(None) => {
            commands.insert_resource(AdapterDiagnostic {
                error: None,
                selected: active_info
                    .map(|a| a.name.clone())
                    .or_else(|| available.first().map(|a| a.name.clone())),
            });
        }
        Err(err) => {
            eprintln!("{err}");
            commands.insert_resource(AdapterDiagnostic {
                error: Some(err),
                selected: None,
            });
            exit.write(AppExit::error());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_adapters() -> Vec<AdapterSummary> {
        vec![
            AdapterSummary {
                name: "NVIDIA GeForce RTX 4090".to_owned(),
                backend: "Vulkan".to_owned(),
                device_type: "DiscreteGpu".to_owned(),
            },
            AdapterSummary {
                name: "AMD Radeon(TM) 8060S Graphics".to_owned(),
                backend: "Dx12".to_owned(),
                device_type: "IntegratedGpu".to_owned(),
            },
            AdapterSummary {
                name: "Microsoft Basic Render Driver".to_owned(),
                backend: "Dx12".to_owned(),
                device_type: "Cpu".to_owned(),
            },
        ]
    }

    #[test]
    fn missing_adapter_errors_listing_available_adapters() {
        let err = validate_requested_adapter(Some("MissingAdapter9000"), &sample_adapters(), false)
            .expect_err("missing adapter should fail without fallback");
        assert!(err.contains("MissingAdapter9000"));
        assert!(err.contains("NVIDIA GeForce RTX 4090"));
        assert!(err.contains("AMD Radeon(TM) 8060S Graphics"));
        assert!(err.contains("Microsoft Basic Render Driver"));
        assert!(err.contains("--allow-adapter-fallback"));
    }

    #[test]
    fn missing_adapter_allows_fallback_when_opted_in() {
        let msg = validate_requested_adapter(Some("MissingAdapter9000"), &sample_adapters(), true)
            .expect("fallback should succeed")
            .expect("fallback warning should be returned");
        assert!(msg.contains("--allow-adapter-fallback"));
        assert!(msg.contains("NVIDIA GeForce RTX 4090"));
    }

    #[test]
    fn matching_adapter_succeeds_case_insensitively() {
        let matched = validate_requested_adapter(Some("rtx 4090"), &sample_adapters(), false)
            .expect("matching adapter should succeed");
        assert_eq!(matched.as_deref(), Some("NVIDIA GeForce RTX 4090"));
        let amd = validate_requested_adapter(Some("8060S"), &sample_adapters(), false)
            .expect("8060S should match");
        assert_eq!(amd.as_deref(), Some("AMD Radeon(TM) 8060S Graphics"));
    }

    #[test]
    fn dual_gpu_dx12_routing_switches_cleanly_between_4090_and_8060s() {
        assert!(is_amd_radeon_name("AMD Radeon(TM) 8060S Graphics"));
        assert!(is_amd_radeon_name("8060s"));
        assert!(!is_amd_radeon_name("NVIDIA GeForce RTX 4090"));

        let s_dx12_flag = configure_wgpu_settings(Some("NVIDIA GeForce RTX 4090"), true);
        assert_eq!(s_dx12_flag.backends, Some(Backends::DX12));
        assert_eq!(
            s_dx12_flag.adapter_name.as_deref(),
            Some("NVIDIA GeForce RTX 4090")
        );

        let s_4090 = configure_wgpu_settings(Some("NVIDIA GeForce RTX 4090"), false);
        assert_eq!(
            s_4090.adapter_name.as_deref(),
            Some("NVIDIA GeForce RTX 4090")
        );

        let s_8060s = configure_wgpu_settings(Some("AMD Radeon(TM) 8060S Graphics"), false);
        assert_eq!(
            s_8060s.adapter_name.as_deref(),
            Some("AMD Radeon(TM) 8060S Graphics")
        );
        if cfg!(target_os = "windows") {
            assert_eq!(s_8060s.backends, Some(Backends::DX12));
            if matches!(s_8060s.dx12_shader_compiler, Dx12Compiler::Fxc) {
                let disabled = s_8060s.disabled_features.unwrap_or_default();
                assert!(disabled.contains(WgpuFeatures::TEXTURE_BINDING_ARRAY));
            }
        }
    }

    #[test]
    fn signed_dxc_discovery_requires_both_dxcompiler_and_dxil() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!("sl_dxc_test_{}_{stamp}", std::process::id()));
        let unsigned_dir = root.join("unsigned");
        let signed_dir = root.join("signed");
        std::fs::create_dir_all(&unsigned_dir).expect("create unsigned test dir");
        std::fs::create_dir_all(&signed_dir).expect("create signed test dir");
        std::fs::write(unsigned_dir.join("dxcompiler.dll"), b"stub")
            .expect("write unsigned dxcompiler.dll");
        std::fs::write(signed_dir.join("dxcompiler.dll"), b"stub")
            .expect("write signed dxcompiler.dll");
        std::fs::write(signed_dir.join("dxil.dll"), b"stub").expect("write signed dxil.dll");

        let found = find_signed_dxc_in_dirs([unsigned_dir.as_path(), signed_dir.as_path()]);
        assert_eq!(found, Some(signed_dir.join("dxcompiler.dll")));
        assert_eq!(find_signed_dxc_in_dirs([unsigned_dir.as_path()]), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn windows_dxc_discovery_is_cached_in_oncelock_and_matches_fxc_predicate() {
        let first = discover_windows_dxc_path();
        let second = discover_windows_dxc_path();
        assert_eq!(first, second);
        if let (Some(a), Some(b)) = (first, second) {
            assert!(std::ptr::eq(a, b), "expected stable OnceLock-cached Path");
        }
        assert_eq!(
            active_dx12_compiler_is_fxc(),
            matches!(resolve_dx12_compiler(), Dx12Compiler::Fxc)
        );
    }

    #[test]
    fn cross_driver_pso_warm_cache_persists_reloads_and_rejects_crate_local_dirs() {
        let ws_cache = resolve_workspace_pso_warm_cache_dir();
        let ws_norm = ws_cache.to_string_lossy().replace('\\', "/");
        assert!(
            ws_norm.ends_with("/local/cache/pso_warm_cache"),
            "unexpected workspace PSO cache path: {ws_norm}"
        );
        assert!(
            !ws_norm.contains("/crates/"),
            "workspace PSO cache path must never point inside crates/*: {ws_norm}"
        );

        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let forbidden = Path::new(env!("CARGO_MANIFEST_DIR")).join("local/pso_bad");
        assert!(
            sync_or_persist_pso_warm_cache_in_dir(
                &forbidden,
                &repo_root,
                "NVIDIA GeForce RTX 4090",
                "Vulkan",
                "vulkan_spirv_1_3"
            )
            .is_err(),
            "must refuse writing inside crates/*/local"
        );
        assert!(!forbidden.exists());

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let tmp_dir =
            std::env::temp_dir().join(format!("sl_pso_warm_{}_{stamp}", std::process::id()));
        let cold_dx12 = sync_or_persist_pso_warm_cache_in_dir(
            &tmp_dir,
            &repo_root,
            "AMD Radeon(TM) 8060S Graphics",
            "Dx12",
            "dx12_dxc_sm66_signed",
        )
        .expect("cold DX12 PSO cache write");
        assert!(!cold_dx12.warm_cache_hit);
        assert!(cold_dx12.manifest.entries.len() >= 4);

        let warm_dx12 = sync_or_persist_pso_warm_cache_in_dir(
            &tmp_dir,
            &repo_root,
            "AMD Radeon(TM) 8060S Graphics",
            "Dx12",
            "dx12_dxc_sm66_signed",
        )
        .expect("warm DX12 PSO cache reload");
        assert!(warm_dx12.warm_cache_hit);
        assert_eq!(warm_dx12.manifest.warm_reload_hits, 1);

        let cold_vk = sync_or_persist_pso_warm_cache_in_dir(
            &tmp_dir,
            &repo_root,
            "NVIDIA GeForce RTX 4090",
            "Vulkan",
            "vulkan_spirv_1_3",
        )
        .expect("cold Vulkan PSO cache write");
        assert!(!cold_vk.warm_cache_hit);
        assert_ne!(cold_vk.manifest_path, warm_dx12.manifest_path);

        let warm_vk = sync_or_persist_pso_warm_cache_in_dir(
            &tmp_dir,
            &repo_root,
            "NVIDIA GeForce RTX 4090",
            "Vulkan",
            "vulkan_spirv_1_3",
        )
        .expect("warm Vulkan PSO cache reload");
        assert!(warm_vk.warm_cache_hit);
        assert_eq!(warm_vk.manifest.warm_reload_hits, 1);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn warm_pso_manifest_short_circuits_redundant_hashing_and_disk_writes_until_invalidated() {
        let stamp = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "sl_pso_shortcircuit_{}_{stamp}",
            std::process::id()
        ));
        let fake_repo = root.join("repo");
        let cache_dir = root.join("cache");
        for &(_, rel) in CANONICAL_PSO_SHADERS {
            let full = fake_repo.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).expect("create fake shader dir");
            }
            std::fs::write(&full, format!("// synthetic shader {rel} v1\n"))
                .expect("write fake shader");
        }

        let (cold, cold_metrics) = sync_or_persist_pso_warm_cache_with_metrics(
            &cache_dir,
            &fake_repo,
            "NVIDIA GeForce RTX 4090",
            0x10DE,
            0x2684,
            "566.36",
            "Vulkan",
            "vulkan_spirv_1_3",
        )
        .expect("cold PSO manifest build");
        assert!(!cold.warm_cache_hit);
        assert_eq!(
            cold.driver_invalidation.validation,
            PsoManifestValidation::ColdBuildNoManifest
        );
        assert_eq!(
            cold_metrics.shader_files_hashed,
            CANONICAL_PSO_SHADERS.len() as u64
        );
        assert_eq!(cold_metrics.manifest_files_written, 2);
        assert!(!cold_metrics.used_in_process_memo);
        assert!(!cold_metrics.used_disk_short_circuit);

        let manifest_stamp_before = file_meta_stamp(&cold.manifest_path);
        let driver_stamp_before = file_meta_stamp(&cold.driver_manifest_path);

        // 1. In-process warm hit: zero shader hashes and zero manifest disk writes.
        let (warm_in_proc, warm1_metrics) = sync_or_persist_pso_warm_cache_with_metrics(
            &cache_dir,
            &fake_repo,
            "NVIDIA GeForce RTX 4090",
            0x10DE,
            0x2684,
            "566.36",
            "Vulkan",
            "vulkan_spirv_1_3",
        )
        .expect("in-process warm PSO hit");
        assert!(warm_in_proc.warm_cache_hit);
        assert_eq!(warm_in_proc.manifest.warm_reload_hits, 1);
        assert_eq!(
            warm_in_proc.driver_invalidation.validation,
            PsoManifestValidation::WarmHitReused
        );
        assert_eq!(warm1_metrics.shader_files_hashed, 0);
        assert_eq!(warm1_metrics.manifest_files_written, 0);
        assert!(warm1_metrics.used_in_process_memo);
        assert_eq!(file_meta_stamp(&cold.manifest_path), manifest_stamp_before);
        assert_eq!(
            file_meta_stamp(&cold.driver_manifest_path),
            driver_stamp_before
        );

        // 2. Simulate a fresh OS process launch by evicting both in-memory memos while keeping
        //    the warm `cache_dir` on disk: still zero `.wesl` shader hashes and zero disk writes!
        warm_manifest_memo().lock().remove(&cold.manifest_path);
        for &(_, rel) in CANONICAL_PSO_SHADERS {
            shader_digest_memo().lock().remove(&fake_repo.join(rel));
        }
        let (warm_fresh_proc, warm2_metrics) = sync_or_persist_pso_warm_cache_with_metrics(
            &cache_dir,
            &fake_repo,
            "NVIDIA GeForce RTX 4090",
            0x10DE,
            0x2684,
            "566.36",
            "Vulkan",
            "vulkan_spirv_1_3",
        )
        .expect("cross-process warm PSO hit");
        assert!(warm_fresh_proc.warm_cache_hit);
        assert_eq!(warm_fresh_proc.manifest.warm_reload_hits, 1);
        assert_eq!(
            warm_fresh_proc.driver_invalidation.validation,
            PsoManifestValidation::WarmHitReused
        );
        assert_eq!(warm2_metrics.shader_files_hashed, 0);
        assert_eq!(warm2_metrics.manifest_files_written, 0);
        assert!(warm2_metrics.used_disk_short_circuit);
        assert_eq!(file_meta_stamp(&cold.manifest_path), manifest_stamp_before);
        assert_eq!(
            file_meta_stamp(&cold.driver_manifest_path),
            driver_stamp_before
        );

        // 3. Editing one `.wesl` shader file immediately invalidates with `InvalidatedShaderTreeChange`
        //    and re-hashes only the edited shader.
        let edited_shader = fake_repo.join(CANONICAL_PSO_SHADERS[0].1);
        std::fs::write(
            &edited_shader,
            "// synthetic shader edited v2 with extra lighting uniform\n",
        )
        .expect("edit fake shader");
        let (shader_invalidated, inv_metrics) = sync_or_persist_pso_warm_cache_with_metrics(
            &cache_dir,
            &fake_repo,
            "NVIDIA GeForce RTX 4090",
            0x10DE,
            0x2684,
            "566.36",
            "Vulkan",
            "vulkan_spirv_1_3",
        )
        .expect("shader-invalidated PSO rebuild");
        assert!(!shader_invalidated.warm_cache_hit);
        assert_eq!(
            shader_invalidated.driver_invalidation.validation,
            PsoManifestValidation::InvalidatedShaderTreeChange
        );
        assert_eq!(shader_invalidated.driver_invalidation.stale_blob_reuse, 0);
        assert_eq!(inv_metrics.shader_files_hashed, 1);
        assert_eq!(inv_metrics.manifest_files_written, 2);

        // 4. Driver update invalidates cleanly without re-hashing unchanged `.wesl` shaders.
        let (driver_invalidated, drv_metrics) = sync_or_persist_pso_warm_cache_with_metrics(
            &cache_dir,
            &fake_repo,
            "NVIDIA GeForce RTX 4090",
            0x10DE,
            0x2684,
            "572.16",
            "Vulkan",
            "vulkan_spirv_1_3",
        )
        .expect("driver-invalidated PSO rebuild");
        assert!(!driver_invalidated.warm_cache_hit);
        assert_eq!(
            driver_invalidated.driver_invalidation.validation,
            PsoManifestValidation::InvalidatedDriverUpdate
        );
        assert_eq!(driver_invalidated.driver_invalidation.stale_blob_reuse, 0);
        assert_eq!(drv_metrics.shader_files_hashed, 0);
        assert_eq!(drv_metrics.manifest_files_written, 2);

        let _ = std::fs::remove_dir_all(&root);
    }
}
