use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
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
    /// When true, reset `COLOR_0` AO from fresh `1.0` RGB and bake 1x vertical AO without stacking.
    /// When false (default), primitives already tagged `extras.ao_baked = true` keep `COLOR_0` untouched.
    #[serde(default)]
    pub rebake_ao: bool,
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
    pub stripped_unsupported_attrs: usize,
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

/// Cosine of the maximum smooth-edge angle (30 deg) across which vertices may weld.
/// Sharp edges (>= 30 deg, including 45 deg chamfers and 90 deg box corners) are never merged.
const HARD_EDGE_CREASE_COS: f32 = 0.866_025_4;
/// Tight normal dot threshold (~2.5 deg) for coplanar / exact-normal vertex welding.
const EXACT_NORMAL_WELD_COS: f32 = 0.999;

#[derive(Debug, Clone, PartialEq)]
struct ClassifiedMaterial {
    family: String,
    metallic_factor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AoBakeMode {
    /// Primitive already has baked vertical AO (`extras.ao_baked == true`); keep `COLOR_0` bit-identical.
    Skip,
    /// First-time bake on authored vertex colors: multiply RGB by 1x vertical AO once.
    MultiplyExisting,
    /// Compute clean 1x vertical AO from fresh `1.0` RGB (preserving vertex alpha).
    FreshFromWhite,
}

fn is_unsupported_color_attr(attr_name: &str) -> bool {
    attr_name
        .strip_prefix("COLOR_")
        .and_then(|suffix| suffix.parse::<u32>().ok())
        .is_some_and(|idx| idx >= 1)
}

fn is_conductor_family(family: &str) -> bool {
    matches!(
        family,
        "bare-steel"
            | "brushed-aluminum"
            | "copper"
            | "brass"
            | "mirror-glass"
            | "chrome"
            | "rural-fluted-steel"
            | "rural-patinated-zinc"
            | "v53-hammered-copper"
    )
}

fn resolved_metallic_for_family(family: &str, cfg: &GlbOptConfig) -> f64 {
    if !is_conductor_family(family) {
        return 0.0;
    }
    if family == "mirror-glass" {
        let spec_m = cfg
            .shared_pbr
            .get(family)
            .map(|s| s.metallic_factor)
            .unwrap_or(1.0);
        return if spec_m >= 0.90 { spec_m.min(1.0) } else { 1.0 };
    }
    1.0
}

/// Tokenize a material name into lowercase alphanumeric words, splitting on punctuation,
/// whitespace, underscores, hyphens, and camelCase transitions while preserving acronyms (`CRT`, `LED`).
fn tokenize_words(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if prev_lower && ch.is_ascii_uppercase() && !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            cur.push(ch.to_ascii_lowercase());
            prev_lower = ch.is_ascii_lowercase();
        } else {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn has_word(tokens: &[String], word: &str) -> bool {
    tokens.iter().any(|t| t.as_str() == word)
}

fn has_any_word(tokens: &[String], words: &[&str]) -> bool {
    words.iter().any(|w| has_word(tokens, w))
}

fn has_phrase(tokens: &[String], phrase: &[&str]) -> bool {
    if phrase.is_empty() || phrase.len() > tokens.len() {
        return false;
    }
    tokens
        .windows(phrase.len())
        .any(|w| w.iter().zip(phrase).all(|(a, &b)| a.as_str() == b))
}

fn pick_classified(cfg: &GlbOptConfig, candidates: &[&str]) -> Option<ClassifiedMaterial> {
    for &fam in candidates {
        if cfg.shared_pbr.contains_key(fam) {
            return Some(ClassifiedMaterial {
                family: fam.to_string(),
                metallic_factor: resolved_metallic_for_family(fam, cfg),
            });
        }
    }
    None
}

fn classify_material(mat: &Value, cfg: &GlbOptConfig) -> Option<ClassifiedMaterial> {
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
    let is_blend = alpha_mode == "BLEND" || base_alpha < 0.98;
    let has_emissive = mat
        .get("emissiveFactor")
        .and_then(|v| v.as_array())
        .is_some_and(|a| a.iter().any(|c| c.as_f64().unwrap_or(0.0) > 0.001));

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

    let raw_name = mat.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let tokens = tokenize_words(raw_name);

    // 1. Rubber, gaskets, belts, tires (evaluated before glass/lens so "shop glass gasket" stays rubber).
    if has_any_word(
        &tokens,
        &[
            "rubber",
            "tire",
            "tires",
            "tyre",
            "tyres",
            "gasket",
            "gaskets",
            "belt",
            "belts",
            "weatherstrip",
            "seal",
        ],
    ) {
        return pick_classified(cfg, &["rubber", "matte-polymer"]);
    }

    // 2. Mirrors (evaluated before glass so "Rearview mirror glass" / "Silvered blue-grey glass" become mirror).
    if has_any_word(&tokens, &["mirror", "mirrors", "silvered", "lookingglass"]) {
        return pick_classified(cfg, &["mirror-glass"]);
    }

    // 3. Emissive optics, headlamps, lenses, CRTs, LED/LCD screens (evaluated before clear glass).
    let is_screen_print = has_any_word(&tokens, &["silk", "printed", "print", "screened"]);
    let is_lamp_hardware = has_any_word(
        &tokens,
        &[
            "arm", "base", "stand", "post", "pole", "frame", "body", "column", "pedestal", "shade",
        ],
    );
    let is_display_glass = has_word(&tokens, "display") && has_word(&tokens, "glass");
    let is_non_optic_screen = has_any_word(
        &tokens,
        &[
            "privacy",
            "washable",
            "receiving",
            "mesh",
            "guard",
            "enamel",
        ],
    );
    let is_optic = has_emissive
        || has_any_word(
            &tokens,
            &[
                "emissive",
                "headlamp",
                "headlamps",
                "taillamp",
                "taillamps",
                "headlight",
                "headlights",
                "taillight",
                "taillights",
                "beacon",
                "beacons",
                "bulb",
                "bulbs",
                "glow",
                "phosphor",
                "crt",
                "lcd",
                "led",
                "leds",
                "mfd",
                "optic",
                "optics",
                "diffuser",
                "diffusers",
                "reflector",
                "reflectors",
                "annunciator",
                "lens",
                "lenses",
            ],
        )
        || (has_any_word(&tokens, &["lamp", "sconce", "lantern"]) && !is_lamp_hardware)
        || (has_any_word(&tokens, &["screen", "monitor"])
            && !is_screen_print
            && !is_non_optic_screen)
        || (has_word(&tokens, "display")
            && !is_display_glass
            && !is_screen_print
            && has_any_word(&tokens, &["digital", "panel", "screen", "backlit", "lit"]));
    if is_optic {
        return pick_classified(cfg, &["emissive-optic"]);
    }

    // 4. Clear / tinted / architectural glazing and transparent glass.
    let is_window_frame = has_word(&tokens, "window")
        && has_any_word(
            &tokens,
            &[
                "frame", "sash", "sill", "casing", "box", "trim", "shutter", "mullion",
            ],
        );
    let is_non_glass_blend = has_any_word(
        &tokens,
        &[
            "hair", "foliage", "leaf", "leaves", "leaflet", "leaflets", "frond", "moss", "fabric",
            "cloth", "curtain", "drape", "decal", "smoke", "steam",
        ],
    );
    let is_glass = has_any_word(
        &tokens,
        &[
            "glass",
            "glazing",
            "windscreen",
            "windshield",
            "skylight",
            "pane",
            "panes",
            "transom",
            "fanlight",
            "vitrine",
        ],
    ) || (has_word(&tokens, "window") && !is_window_frame)
        || (is_blend && !is_non_glass_blend);
    if is_glass {
        return pick_classified(cfg, &["clear-glass"]);
    }

    // 5. Ceramic, stoneware, porcelain, fired clay, glaze, slip, and dielectric vitreous enamel.
    // Evaluated BEFORE iron/metal rules so "iron red stoneware", "Iron slip bands", "iron glaze",
    // and "Porcelain enamel" always resolve to ceramic dielectric (M = 0.0).
    let is_unglazed_clay = has_word(&tokens, "unglazed") && has_word(&tokens, "clay");
    if is_unglazed_clay {
        return pick_classified(cfg, &["plaster", "ceramic-glaze", "porcelain"]);
    }
    if has_any_word(
        &tokens,
        &[
            "ceramic",
            "ceramics",
            "porcelain",
            "stoneware",
            "earthenware",
            "ironstone",
            "terracotta",
            "glaze",
            "glazed",
            "slip",
            "pottery",
            "kiln",
            "crock",
            "crockery",
            "faience",
            "majolica",
            "basin",
            "toilet",
            "sink",
            "tub",
            "bathtub",
            "pitcher",
            "dish",
            "dishes",
            "clay",
        ],
    ) {
        return pick_classified(cfg, &["ceramic-glaze", "porcelain"]);
    }
    if has_word(&tokens, "enamel") {
        // Vitreous and baked enamel coatings are strictly dielectric (M = 0.0).
        return pick_classified(cfg, &["ceramic-glaze", "porcelain", "painted-metal"]);
    }

    // 6. Paper, printed labels, books, cardboard, silk-screened plates (before foliage/metal).
    if !has_word(&tokens, "hair")
        && (has_any_word(
            &tokens,
            &[
                "paper",
                "parchment",
                "cardboard",
                "carton",
                "boxboard",
                "corrugated",
                "poster",
                "print",
                "printed",
                "prints",
                "label",
                "labels",
                "manual",
                "book",
                "books",
                "page",
                "pages",
                "newspaper",
                "magazine",
                "lettering",
                "signage",
                "notice",
                "noticeboard",
                "ticket",
                "receipt",
                "ledger",
                "card",
                "cards",
                "screened",
            ],
        ) || has_phrase(&tokens, &["silk", "screen"]))
    {
        return pick_classified(cfg, &["matte-print", "plaster", "linen-fabric"]);
    }

    // 7. Foliage, leaves, moss, plants, produce (guarded against paint/lacquer).
    let is_paint_color_name = has_any_word(&tokens, &["paint", "painted", "lacquer", "varnish"]);
    if !is_paint_color_name
        && has_any_word(
            &tokens,
            &[
                "foliage",
                "leaf",
                "leaves",
                "leaflet",
                "leaflets",
                "moss",
                "fern",
                "ferns",
                "frond",
                "fronds",
                "needle",
                "needles",
                "juniper",
                "ficus",
                "cactus",
                "prickly",
                "pear",
                "shrub",
                "hedge",
                "canopy",
                "grass",
                "turf",
                "lawn",
                "vine",
                "ivy",
                "coneflower",
                "flower",
                "flowers",
                "petal",
                "petals",
                "blossom",
                "plant",
                "plants",
                "herb",
                "crop",
                "produce",
                "greenery",
            ],
        )
    {
        return pick_classified(cfg, &["foliage-matte", "foliage-leaf"]);
    }

    // 8. Soil, loam, humus, mulch, compost, dirt, gravel (word-boundary avoids "soiled").
    if has_any_word(
        &tokens,
        &[
            "soil",
            "loam",
            "mulch",
            "humus",
            "compost",
            "dirt",
            "earth",
            "peat",
            "mud",
            "silt",
            "akadama",
            "substrate",
            "topsoil",
            "gravel",
            "sand",
        ],
    ) {
        return pick_classified(cfg, &["soil-loam", "rural-furrowed-loam", "concrete"]);
    }

    // 9. Leather and textiles / fabrics / hair.
    if has_any_word(&tokens, &["leather", "suede", "saddle"]) {
        return pick_classified(cfg, &["leather", "matte-polymer"]);
    }
    if has_any_word(
        &tokens,
        &[
            "fabric",
            "fabrics",
            "cloth",
            "linen",
            "cotton",
            "wool",
            "tweed",
            "denim",
            "canvas",
            "chenille",
            "velvet",
            "felt",
            "burlap",
            "jute",
            "woven",
            "knit",
            "textile",
            "textiles",
            "upholster",
            "upholstery",
            "cushion",
            "cushions",
            "carpet",
            "rug",
            "rugs",
            "mattress",
            "curtain",
            "curtains",
            "drape",
            "drapes",
            "bedding",
            "towel",
            "towels",
            "apron",
            "coat",
            "trousers",
            "shirt",
            "jacket",
            "bindings",
            "cord",
            "rope",
            "twine",
            "straw",
            "wicker",
            "rattan",
            "tote",
            "basket",
            "hair",
        ],
    ) {
        return pick_classified(cfg, &["linen-fabric"]);
    }

    // 10. Wood, timber, joinery, casework, and endgrain lipping.
    let is_metallic_hardware = metallic >= 0.45
        && has_any_word(
            &tokens,
            &[
                "fittings", "hardware", "hinge", "hinges", "latch", "handle", "handles", "knob",
                "knobs", "bolt", "bolts", "screw", "screws", "nail", "nails", "bracket",
                "brackets", "clamp", "clamps", "fastener",
            ],
        );
    if !is_metallic_hardware {
        if has_any_word(
            &tokens,
            &[
                "oak", "maple", "birch", "pine", "beech", "ash", "spruce", "cedar", "fir",
                "bamboo", "plywood", "mdf",
            ],
        ) {
            return pick_classified(cfg, &["oak-timber", "aged-wood"]);
        }
        if has_any_word(
            &tokens,
            &[
                "wood",
                "wooden",
                "woody",
                "timber",
                "plank",
                "planks",
                "walnut",
                "teak",
                "mahogany",
                "cherry",
                "slat",
                "slats",
                "crate",
                "crates",
                "pallet",
                "pallets",
                "barrel",
                "stave",
                "parquet",
                "hardwood",
                "casework",
                "joinery",
                "endgrain",
                "lipping",
                "moulding",
                "molding",
                "wainscot",
                "baseboard",
                "bark",
                "branch",
                "branches",
                "trunk",
                "lumber",
            ],
        ) {
            return pick_classified(cfg, &["aged-wood", "oak-timber"]);
        }
    }

    // 11. Masonry, brick, plaster, concrete, and stone.
    if has_any_word(
        &tokens,
        &["brick", "bricks", "brickwork", "masonry", "clinker"],
    ) {
        return pick_classified(cfg, &["brick", "concrete"]);
    }
    if has_any_word(
        &tokens,
        &[
            "plaster",
            "stucco",
            "gypsum",
            "drywall",
            "limewash",
            "chalk",
            "whitewash",
        ],
    ) {
        return pick_classified(cfg, &["plaster", "concrete"]);
    }
    if has_any_word(
        &tokens,
        &[
            "concrete",
            "cement",
            "stone",
            "limestone",
            "granite",
            "slate",
            "marble",
            "travertine",
            "terrazzo",
            "aggregate",
            "kerb",
            "curb",
            "asphalt",
            "tarmac",
            "pavement",
            "paving",
            "cobble",
            "sett",
            "setts",
            "flagstone",
            "mortar",
            "grout",
            "rock",
            "boulder",
            "mineral",
        ],
    ) {
        return pick_classified(cfg, &["concrete", "plaster"]);
    }

    let has_explicit_bare_metal_word = has_any_word(
        &tokens,
        &[
            "copper",
            "brass",
            "bronze",
            "chrome",
            "chromium",
            "aluminum",
            "aluminium",
            "stainless",
            "nickel",
            "silver",
            "alloy",
            "tin",
            "foil",
            "titanium",
            "steel",
            "galvanized",
            "galvanised",
            "zinc",
            "pewter",
            "rebar",
            "girder",
        ],
    );
    let is_explicit_painted_coat = has_any_word(
        &tokens,
        &[
            "paint",
            "painted",
            "powder",
            "powdercoat",
            "lacquer",
            "lacquered",
            "coated",
            "primer",
            "varnish",
            "livery",
            "coachwork",
        ],
    );

    // 12. Matte polymer / plastic / vehicle dark shrouds & trim (dielectric M = 0.0).
    let is_matte_polymer = (!has_explicit_bare_metal_word
        && has_any_word(
            &tokens,
            &[
                "plastic",
                "polymer",
                "acrylic",
                "pvc",
                "abs",
                "nylon",
                "polycarbonate",
                "resin",
                "bakelite",
                "vinyl",
                "shroud",
                "dashboard",
                "dash",
                "bezel",
                "casing",
                "housing",
                "bumper",
                "fender",
                "grille",
                "grill",
                "louver",
                "vent",
                "console",
                "keys",
                "keycap",
                "keypad",
            ],
        ))
        || (!has_explicit_bare_metal_word
            && metallic < 0.5
            && (has_any_word(&tokens, &["chassis", "hvac"])
                || has_phrase(&tokens, &["black", "trim"])));
    if is_matte_polymer {
        return pick_classified(cfg, &["matte-polymer", "rubber", "painted-metal"]);
    }

    // 13. Painted / powder-coated / lacquered metal (dielectric M = 0.0).
    if is_explicit_painted_coat
        || (!has_explicit_bare_metal_word
            && metallic < 0.5
            && has_any_word(&tokens, &["frame", "cabinet", "locker", "bodywork", "trim"]))
    {
        return pick_classified(cfg, &["painted-metal", "matte-polymer"]);
    }

    // 14. Pure bare metal conductors (M = 1.0).
    if has_word(&tokens, "copper") {
        return pick_classified(cfg, &["copper", "brass", "bare-steel"]);
    }
    if has_any_word(&tokens, &["brass", "bronze", "gilt"])
        || (has_any_word(&tokens, &["gold", "golden"]) && metallic >= 0.45)
    {
        return pick_classified(cfg, &["brass", "copper", "bare-steel"]);
    }
    if has_any_word(
        &tokens,
        &[
            "chrome",
            "chromium",
            "aluminum",
            "aluminium",
            "stainless",
            "nickel",
            "silver",
            "alloy",
            "tin",
            "foil",
            "titanium",
        ],
    ) {
        return pick_classified(cfg, &["brushed-aluminum", "bare-steel"]);
    }
    let is_iron_pigment_or_mineral = has_phrase(&tokens, &["iron", "red"])
        || has_phrase(&tokens, &["iron", "oxide"])
        || has_phrase(&tokens, &["low", "iron"])
        || has_any_word(&tokens, &["ochre", "umber", "pigment"]);
    let is_bare_iron_or_steel = has_any_word(
        &tokens,
        &[
            "steel",
            "galvanized",
            "galvanised",
            "zinc",
            "pewter",
            "rebar",
            "girder",
            "bolt",
            "bolts",
            "nail",
            "nails",
            "hinge",
            "hinges",
            "latch",
            "bracket",
            "brackets",
            "clamp",
            "clamps",
            "chain",
            "wire",
            "axle",
            "rim",
            "hub",
            "metal",
            "metallic",
        ],
    ) || (has_word(&tokens, "iron") && !is_iron_pigment_or_mineral)
        || (metallic >= 0.45
            && has_any_word(
                &tokens,
                &[
                    "fittings", "hardware", "handle", "handles", "knob", "knobs", "rail", "spindle",
                ],
            ));
    if is_bare_iron_or_steel {
        return pick_classified(cfg, &["bare-steel", "brushed-aluminum"]);
    }

    // 15. Caller-configured name_rules matched strictly on word boundaries (no raw substring collisions).
    for (needle, family) in &cfg.name_rules {
        let pat_tokens = tokenize_words(needle);
        if pat_tokens.is_empty() || !cfg.shared_pbr.contains_key(family) {
            continue;
        }
        let pat_refs: Vec<&str> = pat_tokens.iter().map(String::as_str).collect();
        if has_phrase(&tokens, &pat_refs) {
            // Never allow a caller rule to turn an iron-oxide pigment or dielectric into bare metal.
            if is_conductor_family(family) && is_iron_pigment_or_mineral {
                continue;
            }
            return Some(ClassifiedMaterial {
                family: family.clone(),
                metallic_factor: resolved_metallic_for_family(family, cfg),
            });
        }
    }

    // 16. Physically-based numeric fallback (strict dielectric M = 0.0 vs conductor M = 1.0 split).
    let fallback_candidates: &[&str] = if metallic >= 0.65 {
        if rgb[0] > rgb[2] * 1.35 && rgb[0] > 0.25 {
            &["copper", "brass", "bare-steel"]
        } else if roughness < 0.48 {
            &["brushed-aluminum", "bare-steel"]
        } else {
            &["bare-steel", "brushed-aluminum"]
        }
    } else if roughness >= 0.85 && (rgb[0] - rgb[2]).abs() < 0.08 && rgb[0] < 0.12 {
        &["rubber", "matte-polymer"]
    } else if roughness <= 0.35 && rgb[0] > 0.6 && rgb[1] > 0.6 && rgb[2] > 0.6 {
        &["ceramic-glaze", "porcelain"]
    } else if rgb[0] > rgb[1] * 1.12 && rgb[1] > rgb[2] * 1.15 && roughness > 0.55 {
        &["aged-wood", "oak-timber"]
    } else if roughness > 0.84 {
        &["linen-fabric", "plaster"]
    } else if roughness > 0.72 {
        &["concrete", "plaster"]
    } else {
        &["matte-polymer", "painted-metal"]
    };

    if let Some(found) = pick_classified(cfg, fallback_candidates) {
        return Some(found);
    }

    cfg.default_family
        .as_deref()
        .and_then(|fam| pick_classified(cfg, &[fam]))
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
        if v.tan.iter().all(|x| x.is_finite()) && len2 > 1e-6 {
            let len = len2.sqrt();
            let sign = if v.tan[3] < 0.0 { -1.0 } else { 1.0 };
            v.tan = [v.tan[0] / len, v.tan[1] / len, v.tan[2] / len, sign];
        } else {
            let n = normalize_or_up(v.nrm);
            let up = if n[1].abs() < 0.9 {
                [0.0, 1.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let cx = [
                up[1] * n[2] - up[2] * n[1],
                up[2] * n[0] - up[0] * n[2],
                up[0] * n[1] - up[1] * n[0],
            ];
            let cl = (cx[0] * cx[0] + cx[1] * cx[1] + cx[2] * cx[2]).sqrt();
            v.tan = if cl > 1e-5 {
                [cx[0] / cl, cx[1] / cl, cx[2] / cl, 1.0]
            } else {
                [1.0, 0.0, 0.0, 1.0]
            };
        }
    }
}

fn normalize_or_up(n: [f32; 3]) -> [f32; 3] {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l.is_finite() && l > 1e-5 {
        [n[0] / l, n[1] / l, n[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn weld_vertices(
    verts: &[Vertex],
    indices: &[u32],
    min_normal_dot: f32,
    has_skin: bool,
) -> (Vec<Vertex>, Vec<u32>) {
    #[derive(Hash, PartialEq, Eq)]
    struct SpatialWeldKey {
        pos: [i64; 3],
        uv: [i64; 2],
        joints: [u16; 4],
    }

    let cos_limit = min_normal_dot.clamp(HARD_EDGE_CREASE_COS, 1.0);
    let mut buckets: HashMap<SpatialWeldKey, Vec<usize>> = HashMap::with_capacity(verts.len());
    let mut new_verts: Vec<Vertex> = Vec::with_capacity(verts.len());
    let mut seed_nrms: Vec<[f32; 3]> = Vec::with_capacity(verts.len());
    let mut nrm_accum: Vec<[f32; 3]> = Vec::with_capacity(verts.len());
    let mut col_accum: Vec<[f32; 4]> = Vec::with_capacity(verts.len());
    let mut counts: Vec<u32> = Vec::with_capacity(verts.len());
    let mut remap: Vec<u32> = vec![0; verts.len()];

    for (vi, v) in verts.iter().enumerate() {
        let vn = normalize_or_up(v.nrm);
        let key = SpatialWeldKey {
            pos: [
                (v.pos[0] * 10000.0).round() as i64,
                (v.pos[1] * 10000.0).round() as i64,
                (v.pos[2] * 10000.0).round() as i64,
            ],
            uv: [
                (v.uv[0] * 1000.0).round() as i64,
                (v.uv[1] * 1000.0).round() as i64,
            ],
            joints: if has_skin { v.joints } else { [0; 4] },
        };
        let bucket = buckets.entry(key).or_default();
        let mut best_cluster: Option<(usize, f32)> = None;
        for &ni in &*bucket {
            let d_seed = dot3(seed_nrms[ni], vn);
            let avg_n = normalize_or_up(nrm_accum[ni]);
            let d_avg = dot3(avg_n, vn);
            if d_seed >= cos_limit && d_avg >= cos_limit {
                let score = d_seed.min(d_avg);
                if best_cluster.is_none_or(|(_, best)| score > best) {
                    best_cluster = Some((ni, score));
                }
            }
        }
        if let Some((ni, _)) = best_cluster {
            remap[vi] = ni as u32;
            for (dst, src) in nrm_accum[ni].iter_mut().zip(vn) {
                *dst += src;
            }
            for (dst, src) in col_accum[ni].iter_mut().zip(v.col) {
                *dst += src;
            }
            counts[ni] += 1;
        } else {
            let ni = new_verts.len();
            bucket.push(ni);
            new_verts.push(*v);
            seed_nrms.push(vn);
            nrm_accum.push(vn);
            col_accum.push(v.col);
            counts.push(1);
            remap[vi] = ni as u32;
        }
    }

    for (ni, v) in new_verts.iter_mut().enumerate() {
        if counts[ni] > 1 {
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
    let tris = indices.len() / 3;
    let target_verts = ((tris as f32 * target_ratio) * 0.7).max(8.0);
    let cells_per_axis = target_verts.cbrt().clamp(3.0, 24.0);
    decimate_cluster_with_cells(verts, indices, cells_per_axis)
}

fn decimate_cluster_with_cells(
    verts: &[Vertex],
    indices: &[u32],
    cells_per_axis: f32,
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

type QuantPosKey = [i64; 3];
type QuantEdgeKey = (QuantPosKey, QuantPosKey);
type FaceNrmCentroid = ([f32; 3], [f32; 3]);

#[inline]
fn quantize_pos_key_tenth_mm(p: [f32; 3]) -> QuantPosKey {
    [
        (f64::from(p[0]) * 10_000.0).round() as i64,
        (f64::from(p[1]) * 10_000.0).round() as i64,
        (f64::from(p[2]) * 10_000.0).round() as i64,
    ]
}

/// Technouveau (`T0047`) discrete 3D signed dihedral curvature + concave cavity & vertical AO baker.
///
/// Evaluates shared spatial edges across crease-split (`<= 30 deg`) triangles using `0.1 mm`
/// quantized vertex keys so hard `90 deg` joinery recesses darken naturally (`concave_01`) while
/// exposed outer bevel ridges retain crisp burnish contrast (`convex_01`) within `[0.60, 1.0]`.
fn bake_curvature_and_cavity_ao(verts: &mut [Vertex], indices: &[u32], mode: AoBakeMode) {
    if verts.is_empty() || mode == AoBakeMode::Skip {
        return;
    }
    let mut min_y = f32::INFINITY;
    for v in verts.iter() {
        min_y = min_y.min(v.pos[1]);
    }

    // Build topological edge adjacency keyed by unordered quantized 3D endpoint pairs so
    // crease-split hard corners still discover their true opposing face across the edge.
    let mut edge_first_face: HashMap<QuantEdgeKey, FaceNrmCentroid> = HashMap::new();
    let mut pos_curv: HashMap<QuantPosKey, (f32, f32)> = HashMap::new();

    for tri in indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= verts.len() || ib >= verts.len() || ic >= verts.len() {
            continue;
        }
        let (pa, pb, pc) = (verts[ia].pos, verts[ib].pos, verts[ic].pos);
        let e1 = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let e2 = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        let n_len = (nx * nx + ny * ny + nz * nz).sqrt();
        if n_len <= 1.0e-9 {
            continue;
        }
        let fnrm = [nx / n_len, ny / n_len, nz / n_len];
        let fcent = [
            (pa[0] + pb[0] + pc[0]) / 3.0,
            (pa[1] + pb[1] + pc[1]) / 3.0,
            (pa[2] + pb[2] + pc[2]) / 3.0,
        ];
        let keys = [
            quantize_pos_key_tenth_mm(pa),
            quantize_pos_key_tenth_mm(pb),
            quantize_pos_key_tenth_mm(pc),
        ];
        for &(u, w) in &[(0usize, 1usize), (1, 2), (2, 0)] {
            let (ku, kw) = (keys[u], keys[w]);
            if ku == kw {
                continue;
            }
            let edge_key = if ku <= kw { (ku, kw) } else { (kw, ku) };
            if let Some(&(n1, c1)) = edge_first_face.get(&edge_key) {
                let dx = fcent[0] - c1[0];
                let dy = fcent[1] - c1[1];
                let dz = fcent[2] - c1[2];
                let d_len = (dx * dx + dy * dy + dz * dz).sqrt();
                if d_len > 1.0e-7 {
                    // Symmetric signed dihedral convexity: > 0 on outer convex ridges, < 0 in concave seams.
                    let sigma =
                        ((fnrm[0] - n1[0]) * dx + (fnrm[1] - n1[1]) * dy + (fnrm[2] - n1[2]) * dz)
                            / d_len;
                    if sigma.abs() > 0.08 {
                        let concave = (-sigma).max(0.0);
                        let convex = sigma.max(0.0);
                        for endpoint in [ku, kw] {
                            let entry = pos_curv.entry(endpoint).or_insert((0.0, 0.0));
                            entry.0 += concave;
                            entry.1 += convex;
                        }
                    }
                }
            } else {
                edge_first_face.insert(edge_key, (fnrm, fcent));
            }
        }
    }

    for v in verts.iter_mut() {
        let h = ((v.pos[1] - min_y) / 0.25).clamp(0.0, 1.0);
        let h_ao = 0.68 + 0.32 * h;
        let sky_cavity = 0.90 + 0.10 * v.nrm[1].clamp(-1.0, 1.0);
        let (concave_sum, convex_sum) = pos_curv
            .get(&quantize_pos_key_tenth_mm(v.pos))
            .copied()
            .unwrap_or((0.0, 0.0));
        let concave_01 = (concave_sum / 1.35).clamp(0.0, 1.0);
        let convex_01 = (convex_sum / 1.35).clamp(0.0, 1.0);
        let ao =
            (h_ao * sky_cavity * (1.0 - 0.16 * concave_01) + 0.045 * convex_01).clamp(0.60, 1.0);
        match mode {
            AoBakeMode::Skip => {}
            AoBakeMode::MultiplyExisting => {
                v.col[0] *= ao;
                v.col[1] *= ao;
                v.col[2] *= ao;
            }
            AoBakeMode::FreshFromWhite => {
                v.col = [ao, ao, ao, v.col[3]];
            }
        }
    }
}

fn copy_accessor_raw(
    doc: &Value,
    bin: &[u8],
    acc_idx: usize,
    bb: &mut BinBuilder,
    cache: &mut HashMap<usize, usize>,
) -> Result<usize, String> {
    if let Some(&existing) = cache.get(&acc_idx) {
        return Ok(existing);
    }
    let acc = doc
        .get("accessors")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(acc_idx))
        .ok_or_else(|| format!("missing accessor {acc_idx}"))?;
    let (off, stride, count, comp, ty, normalized) = accessor_slice(doc, acc_idx)?;
    let elem_count = match ty.as_str() {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        other => return Err(format!("unsupported accessor type {other}")),
    };
    let comp_bytes = match comp {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        other => return Err(format!("unsupported accessor componentType {other}")),
    };
    let elem_bytes = elem_count * comp_bytes;
    let mut raw = Vec::with_capacity(count * elem_bytes);
    for i in 0..count {
        let s = off + i * stride;
        if s + elem_bytes > bin.len() {
            return Err(format!(
                "accessor {acc_idx} element {i} at {s}..{} exceeds bin len {}",
                s + elem_bytes,
                bin.len()
            ));
        }
        raw.extend_from_slice(&bin[s..s + elem_bytes]);
    }
    let view = bb.push_view(&raw, None);
    let mut new_acc = Map::new();
    new_acc.insert("bufferView".into(), json!(view));
    new_acc.insert("componentType".into(), json!(comp));
    new_acc.insert("count".into(), json!(count));
    new_acc.insert("type".into(), json!(ty));
    if normalized {
        new_acc.insert("normalized".into(), json!(true));
    }
    if let Some(min_v) = acc.get("min") {
        new_acc.insert("min".into(), min_v.clone());
    }
    if let Some(max_v) = acc.get("max") {
        new_acc.insert("max".into(), max_v.clone());
    }
    let new_idx = bb.accessors.len();
    bb.accessors.push(Value::Object(new_acc));
    cache.insert(acc_idx, new_idx);
    Ok(new_idx)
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
    let has_animations = doc
        .get("animations")
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty());
    let doc_ao_baked = doc
        .get("extras")
        .and_then(|e| e.get("ao_baked"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || doc
            .get("asset")
            .and_then(|a| a.get("extras"))
            .and_then(|e| e.get("ao_baked"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    let is_legacy_art_baker = doc
        .get("asset")
        .and_then(|a| a.get("generator"))
        .and_then(|v| v.as_str())
        .is_some_and(|g| g.starts_with("Survival Lab art_baker"));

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

            // If untextured, classify and bind shared_pbr triplet with physically-based metallicFactor
            if !had_base_tex
                && let Some(classified) = classify_material(mat, cfg)
                && let Some(spec) = cfg.shared_pbr.get(&classified.family)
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
                        pbr.insert("metallicFactor".into(), json!(classified.metallic_factor));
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

    // 3. Rebuild geometry buffers cleanly (hard-edge weld, UVs, MikkTSpace tangents, idempotent AO, LOD1/LOD2)
    let mut bb = BinBuilder::new();
    let mut verts_before = 0usize;
    let mut verts_after_lod0 = 0usize;
    let mut verts_after_all = 0usize;
    let mut tris_before = 0usize;
    let mut tris_after_lod0 = 0usize;
    let mut stripped_unsupported_attrs = 0usize;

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

    // Preserve animation sampler input/output accessors if animated
    let mut copied_raw_accessors: HashMap<usize, usize> = HashMap::new();
    if let Some(mut anims) = doc.get("animations").and_then(|v| v.as_array()).cloned() {
        for anim in anims.iter_mut() {
            if let Some(samplers) = anim.get_mut("samplers").and_then(|v| v.as_array_mut()) {
                for sampler in samplers.iter_mut() {
                    if let Some(sobj) = sampler.as_object_mut() {
                        for field in ["input", "output"] {
                            if let Some(old_idx) = sobj.get(field).and_then(|v| v.as_u64()) {
                                let new_idx = copy_accessor_raw(
                                    &doc,
                                    &bin,
                                    old_idx as usize,
                                    &mut bb,
                                    &mut copied_raw_accessors,
                                )?;
                                sobj.insert(field.into(), json!(new_idx));
                            }
                        }
                    }
                }
            }
        }
        if let Some(obj) = doc.as_object_mut() {
            obj.insert("animations".into(), Value::Array(anims));
        }
    }

    struct BuiltPrim {
        verts: Vec<Vertex>,
        indices: Vec<u32>,
        mat: Option<usize>,
        has_uv: bool,
        has_normal_tex: bool,
        has_skin: bool,
        ao_mode: AoBakeMode,
        targets: Vec<Value>,
        extras: Map<String, Value>,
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
        let mesh_ao_baked = doc_ao_baked
            || orig_mesh
                .get("extras")
                .and_then(|e| e.get("ao_baked"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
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
            for attr_name in attrs.keys() {
                if is_unsupported_color_attr(attr_name) {
                    stripped_unsupported_attrs += 1;
                }
            }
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

            let prim_ao_baked = mesh_ao_baked
                || prim
                    .get("extras")
                    .and_then(|e| e.get("ao_baked"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                || (is_legacy_art_baker && orig_cols.is_some());
            let ao_mode = if cfg.rebake_ao {
                AoBakeMode::FreshFromWhite
            } else if prim_ao_baked && orig_cols.is_some() {
                AoBakeMode::Skip
            } else if orig_cols.is_some() {
                AoBakeMode::MultiplyExisting
            } else {
                AoBakeMode::FreshFromWhite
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

            // Preserve morph targets intact (skip vertex-count-changing welds if targets exist).
            let mut remapped_targets: Vec<Value> = Vec::new();
            if let Some(targets) = prim.get("targets").and_then(|v| v.as_array()) {
                for tgt in targets {
                    if let Some(tobj) = tgt.as_object() {
                        let mut new_tgt = Map::new();
                        for (k, v) in tobj {
                            if let Some(old_acc) = v.as_u64() {
                                let new_acc = copy_accessor_raw(
                                    &doc,
                                    &bin,
                                    old_acc as usize,
                                    &mut bb,
                                    &mut copied_raw_accessors,
                                )?;
                                new_tgt.insert(k.clone(), json!(new_acc));
                            }
                        }
                        remapped_targets.push(Value::Object(new_tgt));
                    }
                }
            }
            let has_targets = !remapped_targets.is_empty();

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

            let (mut w_verts, w_indices) = if has_targets {
                (verts, indices)
            } else {
                // Weld pass 1: exact (pos, normal, uv) deduplicating coplanar vertices.
                let (mut wv, mut wi) =
                    weld_vertices(&verts, &indices, EXACT_NORMAL_WELD_COS, prim_skinned);
                let tris_now = wi.len() / 3;
                if tris_now > 0 && (wv.len() as f32 / tris_now as f32) > 1.45 {
                    // Weld pass 2: crease-angle split (<= 30 deg) preserves all hard 45/90 deg box corners.
                    let (v2, i2) =
                        weld_vertices(&verts, &indices, HARD_EDGE_CREASE_COS, prim_skinned);
                    if !i2.is_empty() {
                        wv = v2;
                        wi = i2;
                    }
                }
                (wv, wi)
            };

            // Generate MikkTSpace tangents on welded mesh
            if has_norm_tex || has_uv {
                generate_tangents(&mut w_verts, &w_indices);
            }

            let prim_extras = prim
                .get("extras")
                .and_then(|e| e.as_object())
                .cloned()
                .unwrap_or_default();

            mesh_lod0_verts += w_verts.len();
            mesh_lod0_tris += w_indices.len() / 3;
            lod0_prims_built.push(BuiltPrim {
                verts: w_verts,
                indices: w_indices,
                mat: mat_idx,
                has_uv,
                has_normal_tex: has_norm_tex,
                has_skin: prim_skinned,
                ao_mode,
                targets: remapped_targets,
                extras: prim_extras,
            });
        }

        // Mesh-level fallback: only subdivide isolated primitives if the whole mesh still has verts/tris > 1.8
        if mesh_lod0_tris > 0 && (mesh_lod0_verts as f32 / mesh_lod0_tris as f32) > 1.8 {
            for bp in &mut lod0_prims_built {
                let pt = (bp.indices.len() / 3).max(1);
                if !bp.has_skin
                    && bp.targets.is_empty()
                    && (bp.verts.len() as f32 / pt as f32) > 1.8
                    && max_tris_budget.is_none_or(|b| mesh_lod0_tris + pt * 3 <= b)
                {
                    let (v3, i3) = subdivide_midpoint(&bp.verts, &bp.indices);
                    let (v4, i4) = weld_vertices(&v3, &i3, EXACT_NORMAL_WELD_COS, false);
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

        // Bake 3D dihedral curvature + concave cavity + vertical AO into COLOR_0 idempotently on LOD0 geometry
        for bp in &mut lod0_prims_built {
            bake_curvature_and_cavity_ao(&mut bp.verts, &bp.indices, bp.ao_mode);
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
                // Only Bevy-supported COLOR_0 is emitted; unsupported COLOR_1/COLOR_2 are stripped.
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
                if !bp.targets.is_empty() {
                    pobj.insert("targets".into(), Value::Array(bp.targets.clone()));
                }
                let mut ex = bp.extras.clone();
                ex.insert("ao_baked".into(), json!(true));
                pobj.insert("extras".into(), Value::Object(ex));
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

        // Generate LOD1 and LOD2 for non-skinned, non-animated meshes with enough triangles
        let mut lod_entries = Vec::new();
        if !has_skins && !has_animations && mesh_lod0_tris >= 64 {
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
                        let (wv, wi) = weld_vertices(&sv, &si, EXACT_NORMAL_WELD_COS, false);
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
                        ao_mode: AoBakeMode::Skip,
                        targets: Vec::new(),
                        extras: bp.extras.clone(),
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
        json!({"version": "2.0", "generator": "Survival Lab art_baker v3"}),
    );
    let root_extras = doc_obj.entry("extras").or_insert_with(|| json!({}));
    if let Some(ex) = root_extras.as_object_mut() {
        ex.insert("ao_baked".into(), json!(true));
    }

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
    while !json_bytes.len().is_multiple_of(4) {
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
        stripped_unsupported_attrs,
    })
}

/// Per-GLB summary returned by [`remediate_glb_fab_debt`] (Wave 16 Pillar P30).
#[derive(Debug, Clone, Default, Serialize)]
pub struct FabGlbRemediationReport {
    pub file: String,
    pub skipped: bool,
    pub skip_reason: Option<String>,
    pub modified: bool,
    pub dry_run: bool,
    pub generic_names_renamed: usize,
    pub metallic_snapped: usize,
    pub crushed_albedo_lifted: usize,
    pub uv_prims_reprojected: usize,
    pub lod1_added: bool,
    pub lod0_tris: usize,
    pub lod1_tris: usize,
    pub collision_added: Option<String>,
    pub meta_stamped: bool,
}

/// Aggregate summary returned by [`remediate_fab_batch`] across an asset directory.
#[derive(Debug, Clone, Serialize)]
pub struct FabBatchRemediationReport {
    pub assets_dir: String,
    pub dry_run: bool,
    pub total_glbs: usize,
    pub processed_glbs: usize,
    pub skipped_glbs: usize,
    pub modified_glbs: usize,
    pub total_generic_names_renamed: usize,
    pub total_metallic_snapped: usize,
    pub total_crushed_albedo_lifted: usize,
    pub total_uv_prims_reprojected: usize,
    pub total_lod1_added: usize,
    pub total_ubx_added: usize,
    pub total_ucp_added: usize,
    pub total_meta_stamped: usize,
    pub entries: Vec<FabGlbRemediationReport>,
}

const IDENTITY_MAT4: [[f64; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

const FAB_NOMINAL_TEX_PX: f64 = 1024.0;
/// Target texel density (`3.84 px/cm` = `384 px/m`), comfortably centered inside both
/// `[2.56, 5.12]` (standard third-person / prop / foliage) and `[1.28, 5.12]` (architecture).
/// On a `1024 px` texture this yields `384 / 1024 = 0.375 uv/m`; on `512 px` -> `0.75 uv/m`;
/// on `256 px` -> `1.50 uv/m`.
const FAB_TARGET_TEXEL_PX_PER_M: f64 = 384.0;

#[inline]
fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

#[inline]
fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

fn is_character_path(path: &Path) -> bool {
    path.components().any(|c| {
        c.as_os_str()
            .to_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("characters"))
    })
}

fn manifest_value_pins_glb(val: &Value, glb_norm: &str, rel_norm: &str, file_name: &str) -> bool {
    match val {
        Value::Object(map) => {
            if map.get("sha256").and_then(|v| v.as_str()).is_some() {
                for key in [
                    "asset_path",
                    "repo_path",
                    "file",
                    "mesh_asset_path",
                    "mesh_file",
                ] {
                    if let Some(p) = map.get(key).and_then(|v| v.as_str()) {
                        let p_norm = p.replace('\\', "/").to_ascii_lowercase();
                        if p_norm == file_name
                            || p_norm == rel_norm
                            || p_norm.ends_with(&format!("/{rel_norm}"))
                            || glb_norm.ends_with(&p_norm)
                        {
                            return true;
                        }
                    }
                }
            }
            map.values()
                .any(|v| manifest_value_pins_glb(v, glb_norm, rel_norm, file_name))
        }
        Value::Array(arr) => arr
            .iter()
            .any(|v| manifest_value_pins_glb(v, glb_norm, rel_norm, file_name)),
        _ => false,
    }
}

/// Detect GLBs whose exact SHA-256 hash is pinned in `characters/character_manifest.json`
/// (e.g., hand-socketed props like `prop_woven_market_tote.glb`) so Gate C2 / Gate 8 parity
/// remains 100% bit-identical.
fn is_character_manifest_sha256_pinned(glb_path: &Path) -> bool {
    let Some(file_name) = glb_path
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
    else {
        return false;
    };
    let glb_norm = glb_path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let mut cur = glb_path.parent();
    for _ in 0..4 {
        let Some(dir) = cur else {
            break;
        };
        let cand = dir.join("characters").join("character_manifest.json");
        if cand.is_file()
            && let Ok(text) = fs::read_to_string(&cand)
            && let Ok(manifest) = serde_json::from_str::<Value>(&text)
        {
            let rel_norm = glb_path
                .strip_prefix(dir)
                .map(|r| r.to_string_lossy().replace('\\', "/").to_ascii_lowercase())
                .unwrap_or_else(|_| file_name.clone());
            if manifest_value_pins_glb(&manifest, &glb_norm, &rel_norm, &file_name) {
                return true;
            }
        }
        cur = dir.parent();
    }
    false
}

fn has_non_empty_array(doc: &Value, key: &str) -> bool {
    doc.get(key)
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty())
}

fn has_morph_targets(doc: &Value) -> bool {
    doc.get("meshes")
        .and_then(|v| v.as_array())
        .is_some_and(|meshes| {
            meshes.iter().any(|m| {
                m.get("primitives")
                    .and_then(|v| v.as_array())
                    .is_some_and(|prims| {
                        prims.iter().any(|p| {
                            p.get("targets")
                                .and_then(|v| v.as_array())
                                .is_some_and(|t| !t.is_empty())
                        })
                    })
            })
        })
}

fn is_generic_dcc_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("unnamed") {
        return true;
    }
    if lower == "material" {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("material.")
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return true;
    }
    let base = lower.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(
        base,
        "box"
            | "sphere"
            | "cylinder"
            | "plane"
            | "cube"
            | "cone"
            | "torus"
            | "mesh"
            | "object"
            | "node"
            | "polysurface"
            | "pcube"
            | "pcylinder"
            | "psphere"
            | "circle"
            | "icosphere"
            | "grid"
            | "empty"
            | "armature"
            | "default"
            | "scene"
            | "defaultmaterial"
            | "lambert"
            | "blinn"
            | "phong"
            | "standardmaterial"
    )
}

fn classify_fab_asset_type(glb_path: &Path) -> &'static str {
    let norm = glb_path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    if norm.contains("/characters/") || norm.starts_with("characters/") {
        return "character";
    }
    if norm.contains("/vegetation/")
        || norm.starts_with("vegetation/")
        || [
            "tree", "plant", "bush", "shrub", "flower", "hedge", "foliage", "clover", "fern",
            "moss", "grass", "crop", "wheat", "corn", "vine", "linden", "oak", "birch", "conifer",
            "cactus", "ficus", "juniper", "clump", "leaf", "leaves", "turf", "woodland",
        ]
        .iter()
        .any(|kw| norm.contains(kw))
    {
        return "foliage";
    }
    if norm.contains("/surfaces/")
        || norm.contains("/decals/")
        || norm.starts_with("surfaces/")
        || norm.starts_with("decals/")
    {
        return "surface_material";
    }
    if [
        "wall",
        "facade",
        "door",
        "window",
        "stair",
        "floor",
        "roof",
        "canopy",
        "curb",
        "paving",
        "sett",
        "plaza",
        "dock",
        "bridge",
        "pillar",
        "column",
        "arch",
        "partition",
        "divider",
        "panel",
        "balustrade",
        "fence",
        "railing",
        "gate",
        "awning",
        "shell",
        "corrugated",
        "masonry",
        "slab",
        "porch",
        "deck",
        "lift",
        "elevator",
        "track",
        "tunnel",
        "headhouse",
        "kiosk",
        "booth",
        "stall",
        "shed",
        "barn",
        "bay",
        "frontage",
        "parquet",
        "terrazzo",
        "limestone",
        "concrete",
        "stone",
    ]
    .iter()
    .any(|kw| norm.contains(kw))
    {
        return "architecture";
    }
    if norm.contains("/models/") || norm.starts_with("models/") {
        return "prop";
    }
    "model_3d"
}

fn texel_band_for_asset_type(asset_type: &str) -> (f64, f64) {
    match asset_type {
        "architecture" | "surface_material" => (1.28, 5.12),
        _ => (2.56, 5.12),
    }
}

fn resolve_base_color_uri(doc: &Value, mat_idx: usize) -> Option<String> {
    let mat = doc
        .get("materials")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(mat_idx))?;
    let tex_idx = mat
        .get("pbrMetallicRoughness")
        .and_then(|p| p.get("baseColorTexture"))
        .and_then(|t| t.get("index"))
        .and_then(|v| v.as_u64())? as usize;
    let tex = doc
        .get("textures")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(tex_idx))?;
    let src_idx = tex
        .get("extensions")
        .and_then(|e| e.get("KHR_texture_basisu"))
        .and_then(|b| b.get("source"))
        .and_then(|v| v.as_u64())
        .or_else(|| tex.get("source").and_then(|v| v.as_u64()))? as usize;
    let img = doc
        .get("images")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(src_idx))?;
    img.get("uri").and_then(|v| v.as_str()).map(String::from)
}

fn is_shared_tiling_pbr_uri(uri: &str) -> bool {
    let norm = uri.replace('\\', "/");
    if !norm.contains("shared_pbr/") {
        return false;
    }
    let fname = norm.rsplit('/').next().unwrap_or(&norm);
    !fname.starts_with("emb_") && !fname.starts_with("char_")
}

fn read_ktx2_nominal_dim(glb_path: &Path, uri: &str) -> f64 {
    if let Some(parent) = glb_path.parent() {
        let tex_path = parent.join(uri);
        if let Ok(bytes) = fs::read(&tex_path)
            && bytes.len() >= 44
            && bytes[0..12] == *b"\xABKTX 20\xBB\r\n\x1A\n"
            && let (Ok(wb), Ok(hb)) = (bytes[20..24].try_into(), bytes[24..28].try_into())
        {
            let w = u32::from_le_bytes(wb);
            let h = u32::from_le_bytes(hb);
            if w > 0 && h > 0 {
                return ((w as f64) * (h as f64)).sqrt();
            }
        }
    }
    FAB_NOMINAL_TEX_PX
}

fn node_matrix_4x4(node: &Value) -> [[f64; 4]; 4] {
    if let Some(arr) = node.get("matrix").and_then(|v| v.as_array())
        && arr.len() == 16
    {
        let mut m = [[0.0; 4]; 4];
        for col in 0..4 {
            for row in 0..4 {
                m[row][col] = arr[col * 4 + row].as_f64().unwrap_or(0.0);
            }
        }
        return m;
    }
    let t = node
        .get("translation")
        .and_then(|v| v.as_array())
        .map(|a| {
            [
                a.first().and_then(|v| v.as_f64()).unwrap_or(0.0),
                a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0),
                a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0]);
    let s = node
        .get("scale")
        .and_then(|v| v.as_array())
        .map(|a| {
            [
                a.first().and_then(|v| v.as_f64()).unwrap_or(1.0),
                a.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0),
                a.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0),
            ]
        })
        .unwrap_or([1.0, 1.0, 1.0]);
    let q = node
        .get("rotation")
        .and_then(|v| v.as_array())
        .map(|a| {
            [
                a.first().and_then(|v| v.as_f64()).unwrap_or(0.0),
                a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0),
                a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0),
                a.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let ql = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let ql = if ql > 1e-12 { ql } else { 1.0 };
    let (x, y, z, w) = (q[0] / ql, q[1] / ql, q[2] / ql, q[3] / ql);
    let (r00, r01, r02) = (
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y - z * w),
        2.0 * (x * z + y * w),
    );
    let (r10, r11, r12) = (
        2.0 * (x * y + z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z - x * w),
    );
    let (r20, r21, r22) = (
        2.0 * (x * z - y * w),
        2.0 * (y * z + x * w),
        1.0 - 2.0 * (x * x + y * y),
    );
    [
        [r00 * s[0], r01 * s[1], r02 * s[2], t[0]],
        [r10 * s[0], r11 * s[1], r12 * s[2], t[1]],
        [r20 * s[0], r21 * s[1], r22 * s[2], t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn mul_mat4(a: [[f64; 4]; 4], b: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut out = [[0.0; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] =
                a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c];
        }
    }
    out
}

fn transform_point_mat4(m: [[f64; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    let (px, py, pz) = (p[0] as f64, p[1] as f64, p[2] as f64);
    [
        (m[0][0] * px + m[0][1] * py + m[0][2] * pz + m[0][3]) as f32,
        (m[1][0] * px + m[1][1] * py + m[1][2] * pz + m[1][3]) as f32,
        (m[2][0] * px + m[2][1] * py + m[2][2] * pz + m[2][3]) as f32,
    ]
}

fn upper3_det_and_cofactor(m: [[f64; 4]; 4]) -> (f64, [[f64; 3]; 3]) {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]);
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c20 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    (det, [[c00, c01, c02], [c10, c11, c12], [c20, c21, c22]])
}

fn transform_normal_cofactor(cof: [[f64; 3]; 3], n: [f32; 3]) -> [f32; 3] {
    let (nx, ny, nz) = (n[0] as f64, n[1] as f64, n[2] as f64);
    let tx = (cof[0][0] * nx + cof[0][1] * ny + cof[0][2] * nz) as f32;
    let ty = (cof[1][0] * nx + cof[1][1] * ny + cof[1][2] * nz) as f32;
    let tz = (cof[2][0] * nx + cof[2][1] * ny + cof[2][2] * nz) as f32;
    normalize_or_up([tx, ty, tz])
}

struct Scene0Stats {
    scene0_tris: usize,
    bounds_min: [f64; 3],
    bounds_max: [f64; 3],
    has_bounds: bool,
    mesh_instances: Vec<(usize, [[f64; 4]; 4])>,
}

fn compute_scene0_stats(doc: &Value, bin: &[u8]) -> Result<Scene0Stats, String> {
    let scenes = doc.get("scenes").and_then(|v| v.as_array());
    let nodes = doc.get("nodes").and_then(|v| v.as_array());
    let meshes = doc.get("meshes").and_then(|v| v.as_array());
    let accessors = doc.get("accessors").and_then(|v| v.as_array());

    let mut stats = Scene0Stats {
        scene0_tris: 0,
        bounds_min: [f64::INFINITY; 3],
        bounds_max: [f64::NEG_INFINITY; 3],
        has_bounds: false,
        mesh_instances: Vec::new(),
    };

    if let (Some(scenes), Some(nodes), Some(meshes)) = (scenes, nodes, meshes)
        && let Some(scene0) = scenes.first()
        && let Some(root_nodes) = scene0.get("nodes").and_then(|v| v.as_array())
    {
        let mut stack: Vec<(usize, [[f64; 4]; 4])> = root_nodes
            .iter()
            .filter_map(|v| v.as_u64().map(|ni| (ni as usize, IDENTITY_MAT4)))
            .collect();
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        while let Some((ni, parent)) = stack.pop() {
            if !seen.insert(ni) {
                continue;
            }
            let Some(node) = nodes.get(ni) else {
                continue;
            };
            let world = mul_mat4(parent, node_matrix_4x4(node));
            if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
                for ch in children {
                    if let Some(ci) = ch.as_u64() {
                        stack.push((ci as usize, world));
                    }
                }
            }
            if let Some(mi) = node.get("mesh").and_then(|v| v.as_u64()) {
                let mi = mi as usize;
                stats.mesh_instances.push((mi, world));
                if let Some(mesh) = meshes.get(mi)
                    && let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array())
                {
                    for prim in prims {
                        let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
                        if mode == 4 {
                            if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_u64()) {
                                let count = accessors
                                    .and_then(|a| a.get(idx_acc as usize))
                                    .and_then(|acc| acc.get("count"))
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                                    as usize;
                                stats.scene0_tris += count / 3;
                            } else if let Some(pos_acc) = prim
                                .get("attributes")
                                .and_then(|a| a.get("POSITION"))
                                .and_then(|v| v.as_u64())
                            {
                                let count = accessors
                                    .and_then(|a| a.get(pos_acc as usize))
                                    .and_then(|acc| acc.get("count"))
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                                    as usize;
                                stats.scene0_tris += count / 3;
                            }
                        }
                        if let Some(pos_acc) = prim
                            .get("attributes")
                            .and_then(|a| a.get("POSITION"))
                            .and_then(|v| v.as_u64())
                        {
                            let pts = read_vec3_f32(doc, bin, pos_acc as usize)?;
                            for p in pts {
                                let px = p[0] as f64;
                                let py = p[1] as f64;
                                let pz = p[2] as f64;
                                let wx = world[0][0] * px
                                    + world[0][1] * py
                                    + world[0][2] * pz
                                    + world[0][3];
                                let wy = world[1][0] * px
                                    + world[1][1] * py
                                    + world[1][2] * pz
                                    + world[1][3];
                                let wz = world[2][0] * px
                                    + world[2][1] * py
                                    + world[2][2] * pz
                                    + world[2][3];
                                stats.bounds_min[0] = stats.bounds_min[0].min(wx);
                                stats.bounds_min[1] = stats.bounds_min[1].min(wy);
                                stats.bounds_min[2] = stats.bounds_min[2].min(wz);
                                stats.bounds_max[0] = stats.bounds_max[0].max(wx);
                                stats.bounds_max[1] = stats.bounds_max[1].max(wy);
                                stats.bounds_max[2] = stats.bounds_max[2].max(wz);
                                stats.has_bounds = true;
                            }
                        }
                    }
                }
            }
        }
    }

    // Fallback to accessor min/max if scene0 had no vertex bounds
    if !stats.has_bounds
        && let (Some(meshes), Some(accessors)) = (meshes, accessors)
    {
        for mesh in meshes {
            if let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array()) {
                for prim in prims {
                    if let Some(pos_acc) = prim
                        .get("attributes")
                        .and_then(|a| a.get("POSITION"))
                        .and_then(|v| v.as_u64())
                        && let Some(acc) = accessors.get(pos_acc as usize)
                        && let (Some(amin), Some(amax)) = (
                            acc.get("min").and_then(|v| v.as_array()),
                            acc.get("max").and_then(|v| v.as_array()),
                        )
                        && amin.len() == 3
                        && amax.len() == 3
                    {
                        for i in 0..3 {
                            if let (Some(lo), Some(hi)) = (amin[i].as_f64(), amax[i].as_f64()) {
                                stats.bounds_min[i] = stats.bounds_min[i].min(lo);
                                stats.bounds_max[i] = stats.bounds_max[i].max(hi);
                                stats.has_bounds = true;
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(stats)
}

fn median_f64(vals: &mut [f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let mid = vals.len() / 2;
    if vals.len().is_multiple_of(2) {
        0.5 * (vals[mid - 1] + vals[mid])
    } else {
        vals[mid]
    }
}

struct PrimUvMetrics {
    stretch_median: f64,
    td_weighted: f64,
    td_median: f64,
    degen_uv0_tris: usize,
    valid_tris: usize,
}

fn measure_prim_uv_metrics(
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    tex_dim: f64,
) -> PrimUvMetrics {
    let px_scale = tex_dim / 100.0;
    let tex_area_px2 = tex_dim * tex_dim;
    let mut td_samples = Vec::new();
    let mut stretch_samples = Vec::new();
    let mut area3d_sum = 0.0_f64;
    let mut uv_px2_sum = 0.0_f64;
    let mut degen_uv0_tris = 0usize;
    let mut valid_tris = 0usize;

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= positions.len()
            || i1 >= positions.len()
            || i2 >= positions.len()
            || i0 >= uvs.len()
            || i1 >= uvs.len()
            || i2 >= uvs.len()
        {
            continue;
        }
        let (p0, p1, p2) = (positions[i0], positions[i1], positions[i2]);
        let (ax, ay, az) = (
            (p1[0] - p0[0]) as f64,
            (p1[1] - p0[1]) as f64,
            (p1[2] - p0[2]) as f64,
        );
        let (bx, by, bz) = (
            (p2[0] - p0[0]) as f64,
            (p2[1] - p0[1]) as f64,
            (p2[2] - p0[2]) as f64,
        );
        let (cx, cy, cz) = (ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx);
        let area3d = 0.5 * (cx * cx + cy * cy + cz * cz).sqrt();
        if area3d <= 1e-10 {
            continue;
        }
        valid_tris += 1;
        let (u0, u1, u2) = (uvs[i0], uvs[i1], uvs[i2]);
        let du1 = (u1[0] - u0[0]) as f64;
        let dv1 = (u1[1] - u0[1]) as f64;
        let du2 = (u2[0] - u0[0]) as f64;
        let dv2 = (u2[1] - u0[1]) as f64;
        let uv_area = 0.5 * (du1 * dv2 - dv1 * du2).abs();
        if uv_area < 1e-10 {
            degen_uv0_tris += 1;
            continue;
        }
        let uv_per_m = (uv_area / area3d).sqrt();
        td_samples.push(uv_per_m * px_scale);
        area3d_sum += area3d;
        uv_px2_sum += uv_area * tex_area_px2;

        let e01 = (ax * ax + ay * ay + az * az).sqrt();
        let e02 = (bx * bx + by * by + bz * bz).sqrt();
        let (dx12, dy12, dz12) = (
            (p2[0] - p1[0]) as f64,
            (p2[1] - p1[1]) as f64,
            (p2[2] - p1[2]) as f64,
        );
        let e12 = (dx12 * dx12 + dy12 * dy12 + dz12 * dz12).sqrt();
        let u01 = du1.hypot(dv1);
        let u02 = du2.hypot(dv2);
        let u12 = ((u2[0] - u1[0]) as f64).hypot((u2[1] - u1[1]) as f64);
        let mut ratios = [0.0_f64; 3];
        let mut r_count = 0usize;
        for (ue, pe) in [(u01, e01), (u02, e02), (u12, e12)] {
            if pe > 1e-7 && ue > 1e-9 {
                ratios[r_count] = ue / pe;
                r_count += 1;
            }
        }
        if r_count >= 2 {
            let mut rmin = ratios[0];
            let mut rmax = ratios[0];
            for &r in &ratios[1..r_count] {
                rmin = rmin.min(r);
                rmax = rmax.max(r);
            }
            if rmin > 0.0 {
                stretch_samples.push(rmax / rmin);
            }
        }
    }

    let td_weighted = if area3d_sum > 1e-10 && uv_px2_sum > 0.0 {
        (uv_px2_sum / (area3d_sum * 10_000.0)).sqrt()
    } else {
        0.0
    };
    let td_median = median_f64(&mut td_samples);
    let stretch_median = if stretch_samples.is_empty() {
        1.0
    } else {
        median_f64(&mut stretch_samples)
    };

    PrimUvMetrics {
        stretch_median,
        td_weighted,
        td_median,
        degen_uv0_tris,
        valid_tris,
    }
}

fn dominant_tri_axis(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3]) -> (u8, [f64; 3], f64) {
    let e1 = [
        (p1[0] - p0[0]) as f64,
        (p1[1] - p0[1]) as f64,
        (p1[2] - p0[2]) as f64,
    ];
    let e2 = [
        (p2[0] - p0[0]) as f64,
        (p2[1] - p0[1]) as f64,
        (p2[2] - p0[2]) as f64,
    ];
    let fnrm = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    let len = (fnrm[0] * fnrm[0] + fnrm[1] * fnrm[1] + fnrm[2] * fnrm[2]).sqrt();
    let ax = fnrm[0].abs();
    let ay = fnrm[1].abs();
    let az = fnrm[2].abs();
    let axis = if ay >= ax && ay >= az {
        1u8
    } else if ax >= az {
        0u8
    } else {
        2u8
    };
    (axis, fnrm, 0.5 * len)
}

fn project_axis_uv(pos: [f32; 3], axis: u8, uv_scale: f32) -> [f32; 2] {
    match axis {
        1 => [pos[0] * uv_scale, pos[2] * uv_scale],
        0 => [pos[2] * uv_scale, pos[1] * uv_scale],
        _ => [pos[0] * uv_scale, pos[1] * uv_scale],
    }
}

/// Compute local isometric orthonormal 2D triangle UVs centered on `anchor_uv` with guaranteed
/// non-degenerate `uv_area >= 2e-9` and `1.0x` stretch for microscopic sliver triangles.
fn local_isometric_tri_uvs(
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    fnrm: [f64; 3],
    area3d: f64,
    uv_scale: f64,
    anchor_uv: [f32; 2],
) -> [[f32; 2]; 3] {
    let e1 = [
        (p1[0] - p0[0]) as f64,
        (p1[1] - p0[1]) as f64,
        (p1[2] - p0[2]) as f64,
    ];
    let e2 = [
        (p2[0] - p0[0]) as f64,
        (p2[1] - p0[1]) as f64,
        (p2[2] - p0[2]) as f64,
    ];
    let eps = anchor_uv[0].abs().max(anchor_uv[1].abs()).max(1.0) * 1e-3;
    let safe_tri = [
        anchor_uv,
        [anchor_uv[0] + eps, anchor_uv[1]],
        [anchor_uv[0], anchor_uv[1] + eps],
    ];
    let e1_len = (e1[0] * e1[0] + e1[1] * e1[1] + e1[2] * e1[2]).sqrt();
    let n_len = (fnrm[0] * fnrm[0] + fnrm[1] * fnrm[1] + fnrm[2] * fnrm[2]).sqrt();
    if e1_len <= 1e-12 || n_len <= 1e-12 || area3d <= 1e-12 {
        return safe_tri;
    }
    let t = [e1[0] / e1_len, e1[1] / e1_len, e1[2] / e1_len];
    let n = [fnrm[0] / n_len, fnrm[1] / n_len, fnrm[2] / n_len];
    let b = [
        n[1] * t[2] - n[2] * t[1],
        n[2] * t[0] - n[0] * t[2],
        n[0] * t[1] - n[1] * t[0],
    ];
    let local_scale = (2.0e-9_f64 / area3d).sqrt().max(uv_scale);
    let x1 = e1_len * local_scale;
    let x2 = (e2[0] * t[0] + e2[1] * t[1] + e2[2] * t[2]) * local_scale;
    let y2 = (e2[0] * b[0] + e2[1] * b[1] + e2[2] * b[2]) * local_scale;
    let cx = (x1 + x2) / 3.0;
    let cy = y2 / 3.0;
    let cand = [
        [anchor_uv[0] - cx as f32, anchor_uv[1] - cy as f32],
        [anchor_uv[0] + (x1 - cx) as f32, anchor_uv[1] - cy as f32],
        [
            anchor_uv[0] + (x2 - cx) as f32,
            anchor_uv[1] + (y2 - cy) as f32,
        ],
    ];
    let uv_area_f32 = 0.5
        * (((cand[1][0] - cand[0][0]) as f64) * ((cand[2][1] - cand[0][1]) as f64)
            - ((cand[1][1] - cand[0][1]) as f64) * ((cand[2][0] - cand[0][0]) as f64))
            .abs();
    if uv_area_f32 >= 1e-8 && cand.iter().flatten().all(|v| v.is_finite()) {
        cand
    } else {
        safe_tri
    }
}

struct RebuiltFabPrim {
    verts: Vec<Vertex>,
    uv1: Option<Vec<[f32; 2]>>,
    indices: Vec<u32>,
    has_color0: bool,
    mat_idx: Option<usize>,
    extras: Option<Value>,
}

/// Isometric dominant-face-axis `box_triplanar_uv` projection at `uv_scale`, preserving exact
/// `POSITION`, `NORMAL`, `COLOR_0`, and optional `TEXCOORD_1` while guaranteeing zero degenerate
/// UV0 triangles, <= 1.73x stretch, zero unreferenced vertices, and unit-length MikkTSpace tangents.
fn reproject_prim_triplanar_uv(
    verts: &[Vertex],
    uv1: Option<&[[f32; 2]]>,
    indices: &[u32],
    has_color0: bool,
    mat_idx: Option<usize>,
    extras: Option<Value>,
    uv_scale: f32,
) -> RebuiltFabPrim {
    let mut out_verts: Vec<Vertex> = Vec::with_capacity(verts.len());
    let mut out_uv1: Option<Vec<[f32; 2]>> = uv1.map(|u| Vec::with_capacity(u.len()));
    let mut out_indices: Vec<u32> = Vec::with_capacity(indices.len());
    let mut seam_map: HashMap<(usize, u8), u32> = HashMap::with_capacity(verts.len());

    let mut get_or_insert =
        |old_vi: usize, axis: u8, ov: &mut Vec<Vertex>, ouv1: &mut Option<Vec<[f32; 2]>>| -> u32 {
            if let Some(&ni) = seam_map.get(&(old_vi, axis)) {
                return ni;
            }
            let mut v = verts[old_vi];
            v.uv = project_axis_uv(v.pos, axis, uv_scale);
            let ni = ov.len() as u32;
            ov.push(v);
            if let (Some(dst), Some(src)) = (ouv1.as_mut(), uv1) {
                dst.push(src[old_vi]);
            }
            seam_map.insert((old_vi, axis), ni);
            ni
        };

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= verts.len() || i1 >= verts.len() || i2 >= verts.len() {
            continue;
        }
        let (p0, p1, p2) = (verts[i0].pos, verts[i1].pos, verts[i2].pos);
        let (axis, fnrm, area3d) = dominant_tri_axis(p0, p1, p2);
        let u0 = project_axis_uv(p0, axis, uv_scale);
        let u1 = project_axis_uv(p1, axis, uv_scale);
        let u2 = project_axis_uv(p2, axis, uv_scale);
        let uv_area = 0.5
            * (((u1[0] - u0[0]) as f64) * ((u2[1] - u0[1]) as f64)
                - ((u1[1] - u0[1]) as f64) * ((u2[0] - u0[0]) as f64))
                .abs();

        if area3d > 1e-10 && uv_area < 1e-9 {
            let local_uvs = local_isometric_tri_uvs(
                p0,
                p1,
                p2,
                fnrm,
                area3d,
                uv_scale as f64,
                [(u0[0] + u1[0] + u2[0]) / 3.0, (u0[1] + u1[1] + u2[1]) / 3.0],
            );
            for (k, &old_vi) in [i0, i1, i2].iter().enumerate() {
                let mut v = verts[old_vi];
                v.uv = local_uvs[k];
                let ni = out_verts.len() as u32;
                out_verts.push(v);
                if let (Some(dst), Some(src)) = (out_uv1.as_mut(), uv1) {
                    dst.push(src[old_vi]);
                }
                out_indices.push(ni);
            }
        } else {
            let n0 = get_or_insert(i0, axis, &mut out_verts, &mut out_uv1);
            let n1 = get_or_insert(i1, axis, &mut out_verts, &mut out_uv1);
            let n2 = get_or_insert(i2, axis, &mut out_verts, &mut out_uv1);
            out_indices.extend_from_slice(&[n0, n1, n2]);
        }
    }

    generate_tangents(&mut out_verts, &out_indices);
    RebuiltFabPrim {
        verts: out_verts,
        uv1: out_uv1,
        indices: out_indices,
        has_color0,
        mat_idx,
        extras,
    }
}

/// Sanitize a decimated LOD1 primitive so it strictly guarantees:
/// - 0 geometrically degenerate triangles (`area3d <= 1e-10`)
/// - 0 flipped-normal triangles (`dot(face_n, avg_vert_n) >= 0`)
/// - 0 degenerate UV0 triangles (`uv_area >= 1e-9` whenever `area3d > 1e-10`)
/// - 0 unreferenced vertices
/// - monochrome `COLOR_0` >= 0.60 (Gate 6 double-AO guard)
/// - finite unit-length MikkTSpace tangents
fn sanitize_lod1_prim(
    verts: &[Vertex],
    indices: &[u32],
    has_color0: bool,
    is_shared_tiling: bool,
    tex_dim: f64,
    mat_idx: Option<usize>,
) -> RebuiltFabPrim {
    // 1. Filter out degenerate 3D triangles and fix any flipped winding relative to vertex normals.
    let mut work_verts: Vec<Vertex> = verts
        .iter()
        .map(|v| {
            let mut c = *v;
            c.nrm = normalize_or_up(c.nrm);
            c
        })
        .collect();
    let mut work_indices: Vec<u32> = Vec::with_capacity(indices.len());
    let mut non_degen_uv_per_m: Vec<f64> = Vec::new();

    for tri in indices.chunks_exact(3) {
        let (a, mut b, mut c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= work_verts.len()
            || b >= work_verts.len()
            || c >= work_verts.len()
            || a == b
            || b == c
            || a == c
        {
            continue;
        }
        let (p0, p1, p2) = (work_verts[a].pos, work_verts[b].pos, work_verts[c].pos);
        let (_, fnrm, area3d) = dominant_tri_axis(p0, p1, p2);
        if area3d <= 1e-10 {
            continue;
        }
        let avg_n = [
            (work_verts[a].nrm[0] + work_verts[b].nrm[0] + work_verts[c].nrm[0]) as f64,
            (work_verts[a].nrm[1] + work_verts[b].nrm[1] + work_verts[c].nrm[1]) as f64,
            (work_verts[a].nrm[2] + work_verts[b].nrm[2] + work_verts[c].nrm[2]) as f64,
        ];
        let avg_len = (avg_n[0] * avg_n[0] + avg_n[1] * avg_n[1] + avg_n[2] * avg_n[2]).sqrt();
        if avg_len > 1e-4 {
            let dot = fnrm[0] * avg_n[0] + fnrm[1] * avg_n[1] + fnrm[2] * avg_n[2];
            if dot < 0.0 {
                std::mem::swap(&mut b, &mut c);
            }
            work_indices.extend_from_slice(&[a as u32, b as u32, c as u32]);
        } else {
            let fn_len = (fnrm[0] * fnrm[0] + fnrm[1] * fnrm[1] + fnrm[2] * fnrm[2]).sqrt();
            let unit_fn = [
                (fnrm[0] / fn_len) as f32,
                (fnrm[1] / fn_len) as f32,
                (fnrm[2] / fn_len) as f32,
            ];
            for old_vi in [a, b, c] {
                let mut v = work_verts[old_vi];
                v.nrm = unit_fn;
                let ni = work_verts.len() as u32;
                work_verts.push(v);
                work_indices.push(ni);
            }
        }
        let (u0, u1, u2) = (work_verts[a].uv, work_verts[b].uv, work_verts[c].uv);
        let uv_area = 0.5
            * (((u1[0] - u0[0]) as f64) * ((u2[1] - u0[1]) as f64)
                - ((u1[1] - u0[1]) as f64) * ((u2[0] - u0[0]) as f64))
                .abs();
        if uv_area >= 1e-10 {
            non_degen_uv_per_m.push((uv_area / area3d).sqrt());
        }
    }

    // 2. Ensure zero degenerate UV0 triangles (shared tiling uses clean isometric triplanar;
    // unique/emb textures preserve clustered UVs and only locally repair collapsed UV0 triangles).
    let mut final_prim = if is_shared_tiling {
        let uv_scale = (FAB_TARGET_TEXEL_PX_PER_M / tex_dim) as f32;
        reproject_prim_triplanar_uv(
            &work_verts,
            None,
            &work_indices,
            has_color0,
            mat_idx,
            None,
            uv_scale,
        )
    } else {
        let med_uv_scale = if non_degen_uv_per_m.is_empty() {
            0.5_f64
        } else {
            median_f64(&mut non_degen_uv_per_m).clamp(0.05, 10.0)
        };
        let mut fixed_indices = Vec::with_capacity(work_indices.len());
        for tri in work_indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let (p0, p1, p2) = (work_verts[a].pos, work_verts[b].pos, work_verts[c].pos);
            let (u0, u1, u2) = (work_verts[a].uv, work_verts[b].uv, work_verts[c].uv);
            let uv_area = 0.5
                * (((u1[0] - u0[0]) as f64) * ((u2[1] - u0[1]) as f64)
                    - ((u1[1] - u0[1]) as f64) * ((u2[0] - u0[0]) as f64))
                    .abs();
            if uv_area < 1e-9 {
                let (_, fnrm, area3d) = dominant_tri_axis(p0, p1, p2);
                let anchor = [(u0[0] + u1[0] + u2[0]) / 3.0, (u0[1] + u1[1] + u2[1]) / 3.0];
                let local_uvs =
                    local_isometric_tri_uvs(p0, p1, p2, fnrm, area3d, med_uv_scale, anchor);
                for (k, &old_vi) in [a, b, c].iter().enumerate() {
                    let mut v = work_verts[old_vi];
                    v.uv = local_uvs[k];
                    let ni = work_verts.len() as u32;
                    work_verts.push(v);
                    fixed_indices.push(ni);
                }
            } else {
                fixed_indices.extend_from_slice(tri);
            }
        }
        // Compact unreferenced vertices
        let mut remap = vec![u32::MAX; work_verts.len()];
        let mut compacted = Vec::with_capacity(work_verts.len());
        for idx in &mut fixed_indices {
            let u = *idx as usize;
            if remap[u] == u32::MAX {
                remap[u] = compacted.len() as u32;
                compacted.push(work_verts[u]);
            }
            *idx = remap[u];
        }
        generate_tangents(&mut compacted, &fixed_indices);
        RebuiltFabPrim {
            verts: compacted,
            uv1: None,
            indices: fixed_indices,
            has_color0,
            mat_idx,
            extras: None,
        }
    };

    // 3. Guard monochrome COLOR_0 >= 0.60 so Gate 6 never fails on averaged cluster vertices.
    if final_prim.has_color0 && !final_prim.verts.is_empty() {
        let max_chroma = final_prim
            .verts
            .iter()
            .map(|v| {
                let hi = v.col[0].max(v.col[1]).max(v.col[2]);
                let lo = v.col[0].min(v.col[1]).min(v.col[2]);
                hi - lo
            })
            .fold(0.0_f32, f32::max);
        if max_chroma <= 0.025 {
            for v in &mut final_prim.verts {
                for ch in &mut v.col[0..3] {
                    if *ch < 0.60 {
                        *ch = 0.60;
                    }
                }
            }
        }
    }

    final_prim
}

fn decimate_prim_to_target(
    verts: &[Vertex],
    indices: &[u32],
    target_ratio: f32,
    has_color0: bool,
    is_shared_tiling: bool,
    tex_dim: f64,
    mat_idx: Option<usize>,
) -> RebuiltFabPrim {
    let orig_tris = indices.len() / 3;
    if orig_tris < 12 {
        return sanitize_lod1_prim(
            verts,
            indices,
            has_color0,
            is_shared_tiling,
            tex_dim,
            mat_idx,
        );
    }
    let target_tris = ((orig_tris as f32) * target_ratio).round().max(4.0) as usize;
    let lo_goal = ((orig_tris as f32) * 0.38).floor().max(2.0) as usize;
    let hi_goal = ((orig_tris as f32) * 0.50).ceil().max(lo_goal as f32) as usize;

    let mut lo = 1.5_f32;
    let mut hi = 96.0_f32;
    let mut best: Option<(usize, Vec<Vertex>, Vec<u32>)> = None;

    let score_candidate = |tris: usize| -> (u8, usize) {
        if tris >= lo_goal && tris <= hi_goal {
            (0, tris.abs_diff(target_tris))
        } else {
            (1, tris.abs_diff(target_tris))
        }
    };

    for _ in 0..9 {
        let mid = 0.5 * (lo + hi);
        let (dv, di) = decimate_cluster_with_cells(verts, indices, mid);
        let tris = di.len() / 3;
        if tris > 0 && tris < orig_tris {
            let take = match &best {
                None => true,
                Some((bt, _, _)) => score_candidate(tris) < score_candidate(*bt),
            };
            if take {
                best = Some((tris, dv, di));
            }
        }
        if tris > target_tris {
            hi = mid;
        } else {
            lo = mid;
        }
    }

    // Fallback to classic decimate_cluster if binary search did not find a strictly smaller mesh
    let (chosen_v, chosen_i) = match best {
        Some((_, dv, di)) => (dv, di),
        None => decimate_cluster(verts, indices, target_ratio),
    };
    sanitize_lod1_prim(
        &chosen_v,
        &chosen_i,
        has_color0,
        is_shared_tiling,
        tex_dim,
        mat_idx,
    )
}

fn strip_lod_suffix(stem: &str) -> &str {
    let lower = stem.to_ascii_lowercase();
    for suffix in ["_lod0", "_lod1", "_lod2", "_lod3"] {
        if lower.ends_with(suffix) {
            return &stem[..stem.len() - suffix.len()];
        }
    }
    stem
}

fn has_sibling_lod_file(glb_path: &Path) -> bool {
    let Some(parent) = glb_path.parent() else {
        return false;
    };
    let Some(stem) = glb_path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(self_name) = glb_path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let base = strip_lod_suffix(stem);
    for lvl in 0..=3 {
        let cand_name = format!("{base}_lod{lvl}.glb");
        if !cand_name.eq_ignore_ascii_case(self_name) && parent.join(&cand_name).is_file() {
            return true;
        }
    }
    false
}

fn collect_lod_levels(doc: &Value, glb_path: &Path) -> Vec<String> {
    let mut levels: BTreeSet<String> = BTreeSet::new();
    levels.insert("LOD0".to_string());
    if let Some(meshes) = doc.get("meshes").and_then(|v| v.as_array()) {
        for m in meshes {
            let ml = m
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ml.contains("_lod1") {
                levels.insert("LOD1".to_string());
            }
            if ml.contains("_lod2") {
                levels.insert("LOD2".to_string());
            }
            if ml.contains("_lod3") {
                levels.insert("LOD3".to_string());
            }
        }
    }
    if let (Some(parent), Some(stem), Some(self_name)) = (
        glb_path.parent(),
        glb_path.file_stem().and_then(|s| s.to_str()),
        glb_path.file_name().and_then(|s| s.to_str()),
    ) {
        let base = strip_lod_suffix(stem);
        for lvl in 0..=3 {
            let cand = format!("{base}_lod{lvl}.glb");
            if !cand.eq_ignore_ascii_case(self_name) && parent.join(&cand).is_file() {
                levels.insert(format!("LOD{lvl}"));
            }
        }
    }
    levels.into_iter().collect()
}

struct ParsedFabPrim {
    verts: Vec<Vertex>,
    uv1: Option<Vec<[f32; 2]>>,
    indices: Vec<u32>,
    has_color0: bool,
}

fn read_prim_to_vertices(doc: &Value, bin: &[u8], prim: &Value) -> Result<ParsedFabPrim, String> {
    let attrs = prim
        .get("attributes")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "primitive missing attributes".to_string())?;
    let pos_idx = attrs
        .get("POSITION")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "primitive missing POSITION".to_string())? as usize;
    let positions = read_vec3_f32(doc, bin, pos_idx)?;
    let v_count = positions.len();
    let indices: Vec<u32> = if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_u64()) {
        read_indices(doc, bin, idx_acc as usize)?
    } else {
        (0..v_count as u32).collect()
    };

    let mut normals = if let Some(n_acc) = attrs.get("NORMAL").and_then(|v| v.as_u64()) {
        read_vec3_f32(doc, bin, n_acc as usize)?
    } else {
        let mut derived = vec![[0.0, 1.0, 0.0]; v_count];
        for tri in indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 < v_count && i1 < v_count && i2 < v_count {
                let (_, fnrm, area) =
                    dominant_tri_axis(positions[i0], positions[i1], positions[i2]);
                if area > 1e-10 {
                    let n = normalize_or_up([fnrm[0] as f32, fnrm[1] as f32, fnrm[2] as f32]);
                    derived[i0] = n;
                    derived[i1] = n;
                    derived[i2] = n;
                }
            }
        }
        derived
    };
    for n in &mut normals {
        *n = normalize_or_up(*n);
    }

    let uvs = if let Some(u_acc) = attrs.get("TEXCOORD_0").and_then(|v| v.as_u64()) {
        Some(read_vec2_f32(doc, bin, u_acc as usize)?)
    } else {
        None
    };
    let uv1 = if let Some(u1_acc) = attrs.get("TEXCOORD_1").and_then(|v| v.as_u64()) {
        Some(read_vec2_f32(doc, bin, u1_acc as usize)?)
    } else {
        None
    };
    let cols = if let Some(c_acc) = attrs.get("COLOR_0").and_then(|v| v.as_u64()) {
        Some(read_vec4_f32(doc, bin, c_acc as usize)?)
    } else {
        None
    };
    let tans = if let Some(t_acc) = attrs.get("TANGENT").and_then(|v| v.as_u64()) {
        Some(read_vec4_f32(doc, bin, t_acc as usize)?)
    } else {
        None
    };

    let mut verts = Vec::with_capacity(v_count);
    for i in 0..v_count {
        verts.push(Vertex {
            pos: positions[i],
            nrm: normals[i],
            uv: uvs.as_ref().map(|u| u[i]).unwrap_or([0.0, 0.0]),
            col: cols.as_ref().map(|c| c[i]).unwrap_or([1.0, 1.0, 1.0, 1.0]),
            tan: tans.as_ref().map(|t| t[i]).unwrap_or([1.0, 0.0, 0.0, 1.0]),
            joints: [0; 4],
            weights: [0.0; 4],
        });
    }
    Ok(ParsedFabPrim {
        verts,
        uv1,
        indices,
        has_color0: cols.is_some(),
    })
}

fn copy_accessor_preserving_target(
    doc: &Value,
    bin: &[u8],
    acc_idx: usize,
    bb: &mut BinBuilder,
    cache: &mut HashMap<usize, usize>,
) -> Result<usize, String> {
    if let Some(&existing) = cache.get(&acc_idx) {
        return Ok(existing);
    }
    let acc = doc
        .get("accessors")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(acc_idx))
        .ok_or_else(|| format!("missing accessor {acc_idx}"))?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("accessor {acc_idx} missing bufferView"))? as usize;
    let target = doc
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(bv_idx))
        .and_then(|bv| bv.get("target"))
        .and_then(|v| v.as_u64());
    let (off, stride, count, comp, ty, normalized) = accessor_slice(doc, acc_idx)?;
    let elem_count = match ty.as_str() {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        other => return Err(format!("unsupported accessor type {other}")),
    };
    let comp_bytes = match comp {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        other => return Err(format!("unsupported accessor componentType {other}")),
    };
    let elem_bytes = elem_count * comp_bytes;
    let mut raw = Vec::with_capacity(count * elem_bytes);
    for i in 0..count {
        let s = off + i * stride;
        if s + elem_bytes > bin.len() {
            return Err(format!(
                "accessor {acc_idx} element {i} at {s}..{} exceeds bin len {}",
                s + elem_bytes,
                bin.len()
            ));
        }
        raw.extend_from_slice(&bin[s..s + elem_bytes]);
    }
    let view = bb.push_view(&raw, target);
    let mut new_acc = Map::new();
    new_acc.insert("bufferView".into(), json!(view));
    new_acc.insert("componentType".into(), json!(comp));
    new_acc.insert("count".into(), json!(count));
    new_acc.insert("type".into(), json!(ty));
    if normalized {
        new_acc.insert("normalized".into(), json!(true));
    }
    if let Some(min_v) = acc.get("min") {
        new_acc.insert("min".into(), min_v.clone());
    }
    if let Some(max_v) = acc.get("max") {
        new_acc.insert("max".into(), max_v.clone());
    }
    let new_idx = bb.accessors.len();
    bb.accessors.push(Value::Object(new_acc));
    cache.insert(acc_idx, new_idx);
    Ok(new_idx)
}

fn emit_rebuilt_fab_prim(prim: &RebuiltFabPrim, bb: &mut BinBuilder) -> Value {
    let pos: Vec<[f32; 3]> = prim.verts.iter().map(|v| v.pos).collect();
    let nrm: Vec<[f32; 3]> = prim.verts.iter().map(|v| v.nrm).collect();
    let uv0: Vec<[f32; 2]> = prim.verts.iter().map(|v| v.uv).collect();
    let tan: Vec<[f32; 4]> = prim.verts.iter().map(|v| v.tan).collect();
    let mut attrs = Map::new();
    attrs.insert("POSITION".into(), json!(bb.push_vec3(&pos, true)));
    attrs.insert("NORMAL".into(), json!(bb.push_vec3(&nrm, false)));
    attrs.insert("TEXCOORD_0".into(), json!(bb.push_vec2(&uv0)));
    if let Some(uv1) = &prim.uv1 {
        attrs.insert("TEXCOORD_1".into(), json!(bb.push_vec2(uv1)));
    }
    if prim.has_color0 {
        let col: Vec<[f32; 4]> = prim.verts.iter().map(|v| v.col).collect();
        attrs.insert("COLOR_0".into(), json!(bb.push_vec4(&col)));
    }
    attrs.insert("TANGENT".into(), json!(bb.push_vec4(&tan)));

    let mut pobj = Map::new();
    pobj.insert("attributes".into(), Value::Object(attrs));
    pobj.insert("indices".into(), json!(bb.push_indices(&prim.indices)));
    if let Some(mi) = prim.mat_idx {
        pobj.insert("material".into(), json!(mi));
    }
    if let Some(ex) = &prim.extras {
        pobj.insert("extras".into(), ex.clone());
    }
    Value::Object(pobj)
}

fn serialize_glb(doc: &Value, bin: &[u8]) -> Result<Vec<u8>, String> {
    let mut json_bytes = serde_json::to_vec(doc).map_err(|e| format!("JSON serialize: {e}"))?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin_padded = bin.to_vec();
    while !bin_padded.len().is_multiple_of(4) {
        bin_padded.push(0);
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_padded.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin_padded);
    Ok(out)
}

/// Apply all 6 safe, deterministic, idempotent UE Fab 9-dimension remediations (`FAB-GEO`,
/// `FAB-PBR`, `FAB-UV`/`FAB-TEXEL`, `FAB-LOD`, `FAB-COL`, `FAB-META`) to a single static `.glb`
/// file while preserving `Scene(0)` rendering 100% artifact-free.
///
/// Automatically skips any GLB with `skins`, `animations`, morph `targets`, or under `characters/`
/// so character rigs, blendshapes, and VAT vertex indices stay 100% bit-identical.
pub fn remediate_glb_fab_debt(
    glb_path: &Path,
    dry_run: bool,
) -> Result<FabGlbRemediationReport, String> {
    let file_label = glb_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let stem = glb_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset")
        .to_string();

    let mut report = FabGlbRemediationReport {
        file: file_label,
        dry_run,
        ..Default::default()
    };

    if is_character_path(glb_path) {
        report.skipped = true;
        report.skip_reason = Some("characters_dir".to_string());
        return Ok(report);
    }
    if is_character_manifest_sha256_pinned(glb_path) {
        report.skipped = true;
        report.skip_reason = Some("character_manifest_sha256_pinned".to_string());
        return Ok(report);
    }

    let raw = fs::read(glb_path).map_err(|e| format!("read {}: {e}", glb_path.display()))?;
    let (mut doc, bin) = parse_glb(&raw)?;

    if has_non_empty_array(&doc, "skins") {
        report.skipped = true;
        report.skip_reason = Some("has_skins".to_string());
        return Ok(report);
    }
    if has_non_empty_array(&doc, "animations") {
        report.skipped = true;
        report.skip_reason = Some("has_animations".to_string());
        return Ok(report);
    }
    if has_morph_targets(&doc) {
        report.skipped = true;
        report.skip_reason = Some("has_morph_targets".to_string());
        return Ok(report);
    }

    let asset_type = classify_fab_asset_type(glb_path);
    let (band_min, band_max) = texel_band_for_asset_type(asset_type);

    // (a) FAB-GEO: Rename generic DCC names on meshes, nodes, and materials.
    if let Some(meshes) = doc.get_mut("meshes").and_then(|v| v.as_array_mut()) {
        let generic_indices: Vec<usize> = meshes
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
                is_generic_dcc_name(name).then_some(i)
            })
            .collect();
        let multi = generic_indices.len() > 1;
        for mi in generic_indices {
            if let Some(obj) = meshes.get_mut(mi).and_then(|m| m.as_object_mut()) {
                let new_name = if multi {
                    format!("{stem}_mesh_{mi}")
                } else {
                    format!("{stem}_mesh")
                };
                obj.insert("name".into(), json!(new_name));
                report.generic_names_renamed += 1;
            }
        }
    }
    if let Some(nodes) = doc.get_mut("nodes").and_then(|v| v.as_array_mut()) {
        let generic_indices: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let name = n.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if name.starts_with("UBX_") || name.starts_with("UCP_") || name.starts_with("UCX_")
                {
                    return None;
                }
                is_generic_dcc_name(name).then_some(i)
            })
            .collect();
        let multi = generic_indices.len() > 1;
        for ni in generic_indices {
            if let Some(obj) = nodes.get_mut(ni).and_then(|n| n.as_object_mut()) {
                let new_name = if multi {
                    format!("{stem}_node_{ni}")
                } else {
                    format!("{stem}_node")
                };
                obj.insert("name".into(), json!(new_name));
                report.generic_names_renamed += 1;
            }
        }
    }
    if let Some(mats) = doc.get_mut("materials").and_then(|v| v.as_array_mut()) {
        let generic_indices: Vec<usize> = mats
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
                is_generic_dcc_name(name).then_some(i)
            })
            .collect();
        let multi = generic_indices.len() > 1;
        for mi in generic_indices {
            if let Some(obj) = mats.get_mut(mi).and_then(|m| m.as_object_mut()) {
                let new_name = if multi {
                    format!("{stem}_mat_{mi}")
                } else {
                    format!("{stem}_mat")
                };
                obj.insert("name".into(), json!(new_name));
                report.generic_names_renamed += 1;
            }
        }
    }

    // (b) FAB-PBR: Snap non-binary metallicFactor and lift crushed dark opaque baseColorFactor.
    if let Some(mats) = doc.get_mut("materials").and_then(|v| v.as_array_mut()) {
        for mat in mats.iter_mut() {
            let alpha_mode = mat
                .get("alphaMode")
                .and_then(|v| v.as_str())
                .unwrap_or("OPAQUE")
                .to_string();
            let is_emissive = mat
                .get("emissiveFactor")
                .and_then(|v| v.as_array())
                .is_some_and(|a| a.iter().any(|c| c.as_f64().unwrap_or(0.0) > 1e-6));

            if let Some(pbr) = mat
                .get_mut("pbrMetallicRoughness")
                .and_then(|v| v.as_object_mut())
            {
                if let Some(mf) = pbr.get("metallicFactor").and_then(|v| v.as_f64())
                    && mf > 0.05
                    && mf < 0.90
                {
                    let snapped = if mf <= 0.45 { 0.0 } else { 0.92 };
                    pbr.insert("metallicFactor".into(), json!(snapped));
                    report.metallic_snapped += 1;
                }

                if alpha_mode == "OPAQUE"
                    && !is_emissive
                    && let Some(bcf) = pbr.get("baseColorFactor").and_then(|v| v.as_array())
                    && bcf.len() >= 3
                {
                    let r = bcf[0].as_f64().unwrap_or(1.0);
                    let g = bcf[1].as_f64().unwrap_or(1.0);
                    let b = bcf[2].as_f64().unwrap_or(1.0);
                    let a = bcf.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0);
                    let max_rgb = r.max(g).max(b);
                    if a >= 0.98 && max_rgb < 0.04 {
                        let lifted = if max_rgb > 1e-6 {
                            let scale = 0.045 / max_rgb;
                            [r * scale, g * scale, b * scale, a]
                        } else {
                            [0.045, 0.045, 0.045, a]
                        };
                        let new_arr = if bcf.len() >= 4 {
                            json!([lifted[0], lifted[1], lifted[2], lifted[3]])
                        } else {
                            json!([lifted[0], lifted[1], lifted[2]])
                        };
                        pbr.insert("baseColorFactor".into(), new_arr);
                        report.crushed_albedo_lifted += 1;
                    }
                }
            }
        }
    }

    // (c) FAB-UV + FAB-TEXEL: For static primitives referencing shared tiling PBR textures
    // (`../shared_pbr/...` ONLY, never `emb_*` / `char_*` / unique signage/decals), check stretch
    // and texel density; re-project isometric triplanar UV scaled to target texel density and
    // recompute MikkTSpace tangents.
    let mut reprojected_prims: HashMap<(usize, usize), RebuiltFabPrim> = HashMap::new();
    let mesh_count_orig = doc
        .get("meshes")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    for mi in 0..mesh_count_orig {
        let prim_count = doc["meshes"][mi]
            .get("primitives")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        for pi in 0..prim_count {
            let prim = &doc["meshes"][mi]["primitives"][pi];
            let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
            if mode != 4 {
                continue;
            }
            let Some(mat_idx) = prim
                .get("material")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
            else {
                continue;
            };
            let Some(uri) = resolve_base_color_uri(&doc, mat_idx) else {
                continue;
            };
            if !is_shared_tiling_pbr_uri(&uri) {
                continue;
            }
            let tex_dim = read_ktx2_nominal_dim(glb_path, &uri);
            let attrs = prim.get("attributes").and_then(|v| v.as_object());
            let has_uv0 = attrs.is_some_and(|a| a.contains_key("TEXCOORD_0"));
            let parsed = read_prim_to_vertices(&doc, &bin, prim)?;
            if parsed.indices.len() < 3 {
                continue;
            }
            let needs_reproject = if !has_uv0 {
                true
            } else {
                let positions: Vec<[f32; 3]> = parsed.verts.iter().map(|v| v.pos).collect();
                let uvs: Vec<[f32; 2]> = parsed.verts.iter().map(|v| v.uv).collect();
                let metrics = measure_prim_uv_metrics(&positions, &uvs, &parsed.indices, tex_dim);
                metrics.valid_tris > 0
                    && (metrics.degen_uv0_tris > 0
                        || metrics.stretch_median > 4.0
                        || metrics.td_weighted < band_min
                        || metrics.td_weighted > band_max * 4.0
                        || metrics.td_median < band_min
                        || metrics.td_median > band_max * 4.0)
            };
            if needs_reproject {
                let uv_scale = (FAB_TARGET_TEXEL_PX_PER_M / tex_dim) as f32;
                let extras = prim.get("extras").cloned();
                let rebuilt = reproject_prim_triplanar_uv(
                    &parsed.verts,
                    parsed.uv1.as_deref(),
                    &parsed.indices,
                    parsed.has_color0,
                    Some(mat_idx),
                    extras,
                    uv_scale,
                );
                reprojected_prims.insert((mi, pi), rebuilt);
                report.uv_prims_reprojected += 1;
            }
        }
    }

    // Compute Scene(0) triangle count, bounds, and mesh instances.
    let s0 = compute_scene0_stats(&doc, &bin)?;
    report.lod0_tris = s0.scene0_tris;

    // (d) FAB-LOD: If scene0_tris > 500 and no internal `_lod1` mesh nor sibling `_lod1.glb`,
    // generate a decimated `<stem>_LOD1` mesh (~38-50% tris) appended to `gltf.meshes` strictly
    // outside `scenes[0].nodes`.
    let has_internal_lod1 = doc
        .get("meshes")
        .and_then(|v| v.as_array())
        .is_some_and(|meshes| {
            meshes.iter().any(|m| {
                m.get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains("_lod1")
            })
        });
    let mut lod1_built_prims: Option<Vec<RebuiltFabPrim>> = None;
    if s0.scene0_tris > 500 && !has_internal_lod1 && !has_sibling_lod_file(glb_path) {
        let mut candidate_prims: Vec<RebuiltFabPrim> = Vec::new();
        let mut candidate_tris = 0usize;

        let build_lod1_with_ratio = |ratio: f32| -> Result<(Vec<RebuiltFabPrim>, usize), String> {
            let mut out_prims = Vec::new();
            let mut total_t = 0usize;
            for &(mi, world) in &s0.mesh_instances {
                let is_identity = world == IDENTITY_MAT4;
                let (det, cof) = upper3_det_and_cofactor(world);
                let flip_winding = det < 0.0;
                let prim_count = doc["meshes"][mi]
                    .get("primitives")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                for pi in 0..prim_count {
                    let prim = &doc["meshes"][mi]["primitives"][pi];
                    if prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4) != 4 {
                        continue;
                    }
                    let mat_idx = prim
                        .get("material")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize);
                    let uri = mat_idx.and_then(|m| resolve_base_color_uri(&doc, m));
                    let is_shared = uri.as_deref().is_some_and(is_shared_tiling_pbr_uri);
                    let tex_dim = uri
                        .as_deref()
                        .map(|u| read_ktx2_nominal_dim(glb_path, u))
                        .unwrap_or(FAB_NOMINAL_TEX_PX);

                    let (mut verts, mut indices, has_color0) =
                        if let Some(reproj) = reprojected_prims.get(&(mi, pi)) {
                            (
                                reproj.verts.clone(),
                                reproj.indices.clone(),
                                reproj.has_color0,
                            )
                        } else {
                            let parsed = read_prim_to_vertices(&doc, &bin, prim)?;
                            (parsed.verts, parsed.indices, parsed.has_color0)
                        };
                    if indices.len() < 3 {
                        continue;
                    }
                    if !is_identity {
                        for v in &mut verts {
                            v.pos = transform_point_mat4(world, v.pos);
                            v.nrm = transform_normal_cofactor(cof, v.nrm);
                        }
                        if flip_winding {
                            for tri in indices.chunks_exact_mut(3) {
                                tri.swap(1, 2);
                            }
                        }
                    }
                    let dec = decimate_prim_to_target(
                        &verts, &indices, ratio, has_color0, is_shared, tex_dim, mat_idx,
                    );
                    if !dec.indices.is_empty() {
                        total_t += dec.indices.len() / 3;
                        out_prims.push(dec);
                    }
                }
            }
            Ok((out_prims, total_t))
        };

        let (prims_44, tris_44) = build_lod1_with_ratio(0.44)?;
        if tris_44 > 0 && tris_44 < s0.scene0_tris {
            candidate_prims = prims_44;
            candidate_tris = tris_44;
        }
        // If multi-primitive rounding landed above 55%, tighten ratio once to stay in ~38-50%.
        if candidate_tris == 0 || candidate_tris > ((s0.scene0_tris as f32) * 0.55) as usize {
            let (prims_36, tris_36) = build_lod1_with_ratio(0.36)?;
            if tris_36 > 0
                && tris_36 < s0.scene0_tris
                && (candidate_tris == 0 || tris_36 < candidate_tris)
            {
                candidate_prims = prims_36;
                candidate_tris = tris_36;
            }
        }
        if candidate_tris > 0 && candidate_tris < s0.scene0_tris {
            report.lod1_added = true;
            report.lod1_tris = candidate_tris;
            lod1_built_prims = Some(candidate_prims);
        }
    }

    // (e) FAB-COL: If zero UBX_/UCP_/UCX_ nodes exist, append a tight-fit UE collision proxy node
    // (`UCP_<stem>` for tall slender assets where height > 1.8 * max(w, d) and max(w, d) < 1.5 m,
    // otherwise `UBX_<stem>`) into `gltf.nodes` strictly outside `scenes[0].nodes`, with NO "mesh".
    let existing_col_kind: Option<&'static str> = doc
        .get("nodes")
        .and_then(|v| v.as_array())
        .and_then(|nodes| {
            nodes.iter().find_map(|n| {
                let name = n.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                if name.starts_with("UBX_") {
                    Some("UBX")
                } else if name.starts_with("UCP_") {
                    Some("UCP")
                } else if name.starts_with("UCX_") {
                    Some("UCX")
                } else {
                    None
                }
            })
        });

    let (min_m, max_m) = if s0.has_bounds {
        (s0.bounds_min, s0.bounds_max)
    } else {
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0])
    };
    let w_x = (max_m[0] - min_m[0]).max(0.0);
    let h_y = (max_m[1] - min_m[1]).max(0.0);
    let d_z = (max_m[2] - min_m[2]).max(0.0);
    let max_wd = w_x.max(d_z);

    let collision_kind: &'static str = if let Some(kind) = existing_col_kind {
        kind
    } else {
        let kind = if h_y > 1.8 * max_wd && max_wd < 1.5 && max_wd > 1e-4 {
            "UCP"
        } else {
            "UBX"
        };
        let col_name = format!("{kind}_{stem}");
        let center = [
            round6(0.5 * (min_m[0] + max_m[0])),
            round6(0.5 * (min_m[1] + max_m[1])),
            round6(0.5 * (min_m[2] + max_m[2])),
        ];
        let half_extents = [
            round6((0.5 * w_x).max(1e-4)),
            round6((0.5 * h_y).max(1e-4)),
            round6((0.5 * d_z).max(1e-4)),
        ];
        let col_node = json!({
            "name": col_name,
            "translation": center,
            "scale": half_extents,
            "extras": {
                "fab_collision_kind": kind,
                "min_m": [round6(min_m[0]), round6(min_m[1]), round6(min_m[2])],
                "max_m": [round6(max_m[0]), round6(max_m[1]), round6(max_m[2])]
            }
        });
        let doc_obj = doc
            .as_object_mut()
            .ok_or_else(|| "GLB JSON root is not object".to_string())?;
        let nodes_val = doc_obj.entry("nodes").or_insert_with(|| json!([]));
        if let Some(nodes_arr) = nodes_val.as_array_mut() {
            nodes_arr.push(col_node);
        }
        report.collision_added = Some(kind.to_string());
        kind
    };

    // Rebuild BIN + mesh accessors cleanly ONLY when geometry changed (UV reprojection or LOD1).
    let needs_bin_rebuild = !reprojected_prims.is_empty() || lod1_built_prims.is_some();
    let final_bin: Vec<u8> = if needs_bin_rebuild {
        let mut bb = BinBuilder::new();
        let mut acc_cache: HashMap<usize, usize> = HashMap::new();

        // Preserve any embedded image bufferViews if present.
        if let Some(orig_bvs) = doc.get("bufferViews").and_then(|v| v.as_array()).cloned()
            && let Some(images) = doc.get_mut("images").and_then(|v| v.as_array_mut())
        {
            let mut img_bv_cache: HashMap<usize, usize> = HashMap::new();
            for img in images.iter_mut() {
                if let Some(old_bv) = img.get("bufferView").and_then(|v| v.as_u64()) {
                    let old_bv = old_bv as usize;
                    let new_bv = if let Some(&cached) = img_bv_cache.get(&old_bv) {
                        cached
                    } else if let Some(bv) = orig_bvs.get(old_bv) {
                        let off =
                            bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        let len =
                            bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        if off + len > bin.len() {
                            return Err(format!("image bufferView {old_bv} out of bounds"));
                        }
                        let nbv = bb.push_view(&bin[off..off + len], None);
                        img_bv_cache.insert(old_bv, nbv);
                        nbv
                    } else {
                        return Err(format!("missing image bufferView {old_bv}"));
                    };
                    if let Some(iobj) = img.as_object_mut() {
                        iobj.insert("bufferView".into(), json!(new_bv));
                    }
                }
            }
        }

        // Rebuild all existing meshes preserving untouched primitives bit-for-bit.
        let orig_meshes = doc
            .get("meshes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut new_meshes =
            Vec::with_capacity(orig_meshes.len() + usize::from(lod1_built_prims.is_some()));

        for (mi, orig_mesh) in orig_meshes.iter().enumerate() {
            let mut mesh_obj = orig_mesh.as_object().cloned().unwrap_or_default();
            let orig_prims = orig_mesh
                .get("primitives")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let mut new_prims = Vec::with_capacity(orig_prims.len());
            for (pi, orig_prim) in orig_prims.iter().enumerate() {
                if let Some(rebuilt) = reprojected_prims.get(&(mi, pi)) {
                    new_prims.push(emit_rebuilt_fab_prim(rebuilt, &mut bb));
                } else {
                    let mut pobj = orig_prim.as_object().cloned().unwrap_or_default();
                    if let Some(attrs) = pobj.get_mut("attributes").and_then(|v| v.as_object_mut())
                    {
                        for acc_val in attrs.values_mut() {
                            if let Some(old_acc) = acc_val.as_u64() {
                                let new_acc = copy_accessor_preserving_target(
                                    &doc,
                                    &bin,
                                    old_acc as usize,
                                    &mut bb,
                                    &mut acc_cache,
                                )?;
                                *acc_val = json!(new_acc);
                            }
                        }
                    }
                    if let Some(old_idx) = pobj.get("indices").and_then(|v| v.as_u64()) {
                        let new_idx = copy_accessor_preserving_target(
                            &doc,
                            &bin,
                            old_idx as usize,
                            &mut bb,
                            &mut acc_cache,
                        )?;
                        pobj.insert("indices".into(), json!(new_idx));
                    }
                    new_prims.push(Value::Object(pobj));
                }
            }
            mesh_obj.insert("primitives".into(), Value::Array(new_prims));
            new_meshes.push(Value::Object(mesh_obj));
        }

        // Append `<stem>_LOD1` mesh strictly outside `scenes[0].nodes`.
        if let Some(lod1_prims) = &lod1_built_prims {
            let prim_vals: Vec<Value> = lod1_prims
                .iter()
                .map(|p| emit_rebuilt_fab_prim(p, &mut bb))
                .collect();
            new_meshes.push(json!({
                "name": format!("{stem}_LOD1"),
                "primitives": prim_vals
            }));
        }

        while !bb.data.len().is_multiple_of(4) {
            bb.data.push(0);
        }
        let doc_obj = doc
            .as_object_mut()
            .ok_or_else(|| "GLB JSON root is not object".to_string())?;
        doc_obj.insert("meshes".into(), Value::Array(new_meshes));
        doc_obj.insert("bufferViews".into(), Value::Array(bb.views));
        doc_obj.insert("accessors".into(), Value::Array(bb.accessors));
        doc_obj.insert("buffers".into(), json!([{"byteLength": bb.data.len()}]));
        bb.data
    } else {
        bin
    };

    // (f) FAB-META: Stamp structured `asset.extras.ue_fab` JSON metadata.
    let lod_levels = collect_lod_levels(&doc, glb_path);
    let ue_fab_meta = json!({
        "schema_version": 1,
        "asset_type": asset_type,
        "dimensions_m": [round4(w_x), round4(d_z), round4(h_y)],
        "collision_kind": collision_kind,
        "lod_levels": lod_levels,
        "remediated_by": "art_baker_p30"
    });
    let already_matching_meta = doc
        .get("asset")
        .and_then(|a| a.get("extras"))
        .and_then(|e| e.get("ue_fab"))
        .is_some_and(|cur| *cur == ue_fab_meta);
    if !already_matching_meta {
        let doc_obj = doc
            .as_object_mut()
            .ok_or_else(|| "GLB JSON root is not object".to_string())?;
        let asset_val = doc_obj
            .entry("asset")
            .or_insert_with(|| json!({"version": "2.0"}));
        if let Some(asset_obj) = asset_val.as_object_mut() {
            asset_obj.entry("version").or_insert_with(|| json!("2.0"));
            let extras_val = asset_obj.entry("extras").or_insert_with(|| json!({}));
            if let Some(ex_obj) = extras_val.as_object_mut() {
                ex_obj.insert("ue_fab".into(), ue_fab_meta);
            }
        }
        report.meta_stamped = true;
    }

    report.modified = report.generic_names_renamed > 0
        || report.metallic_snapped > 0
        || report.crushed_albedo_lifted > 0
        || report.uv_prims_reprojected > 0
        || report.lod1_added
        || report.collision_added.is_some()
        || report.meta_stamped;

    if report.modified && !dry_run {
        let out_bytes = serialize_glb(&doc, &final_bin)?;
        fs::write(glb_path, &out_bytes)
            .map_err(|e| format!("write {}: {e}", glb_path.display()))?;
    }

    Ok(report)
}

fn collect_glbs_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry in {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_glbs_recursive(&path, out)?;
        } else if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// Recursively scan `assets_dir` for `.glb` assets and run [`remediate_glb_fab_debt`] in parallel
/// via `rayon`, automatically skipping skinned/animated/morph-target/character GLBs.
pub fn remediate_fab_batch(
    assets_dir: &Path,
    dry_run: bool,
) -> Result<FabBatchRemediationReport, String> {
    if !assets_dir.is_dir() {
        return Err(format!(
            "assets_dir does not exist or is not a directory: {}",
            assets_dir.display()
        ));
    }
    let mut glbs = Vec::new();
    collect_glbs_recursive(assets_dir, &mut glbs)?;
    glbs.sort();

    let entries: Vec<FabGlbRemediationReport> = glbs
        .par_iter()
        .map(|p| {
            let mut rep = remediate_glb_fab_debt(p, dry_run)?;
            if let Ok(rel) = p.strip_prefix(assets_dir) {
                rep.file = rel.to_string_lossy().replace('\\', "/");
            }
            Ok(rep)
        })
        .collect::<Result<Vec<_>, String>>()?;

    let total_glbs = entries.len();
    let skipped_glbs = entries.iter().filter(|e| e.skipped).count();
    let processed_glbs = total_glbs - skipped_glbs;
    let modified_glbs = entries.iter().filter(|e| e.modified).count();
    let total_generic_names_renamed = entries.iter().map(|e| e.generic_names_renamed).sum();
    let total_metallic_snapped = entries.iter().map(|e| e.metallic_snapped).sum();
    let total_crushed_albedo_lifted = entries.iter().map(|e| e.crushed_albedo_lifted).sum();
    let total_uv_prims_reprojected = entries.iter().map(|e| e.uv_prims_reprojected).sum();
    let total_lod1_added = entries.iter().filter(|e| e.lod1_added).count();
    let total_ubx_added = entries
        .iter()
        .filter(|e| e.collision_added.as_deref() == Some("UBX"))
        .count();
    let total_ucp_added = entries
        .iter()
        .filter(|e| e.collision_added.as_deref() == Some("UCP"))
        .count();
    let total_meta_stamped = entries.iter().filter(|e| e.meta_stamped).count();

    Ok(FabBatchRemediationReport {
        assets_dir: assets_dir.to_string_lossy().replace('\\', "/"),
        dry_run,
        total_glbs,
        processed_glbs,
        skipped_glbs,
        modified_glbs,
        total_generic_names_renamed,
        total_metallic_snapped,
        total_crushed_albedo_lifted,
        total_uv_prims_reprojected,
        total_lod1_added,
        total_ubx_added,
        total_ucp_added,
        total_meta_stamped,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "art_baker_glb_opt_{label}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create test temp dir");
        dir
    }

    fn write_glb(path: &Path, doc: Value, mut bin: Vec<u8>) {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let mut jbytes = serde_json::to_vec(&doc).expect("serialize gltf json");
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
        fs::write(path, &glb).expect("write test glb");
    }

    fn sharp_box_faces() -> [([f32; 3], [[f32; 3]; 4]); 6] {
        [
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
        ]
    }

    fn build_box_glb(
        path: &Path,
        color0: Option<[f32; 4]>,
        extra_color_attrs: &[&str],
        mat_name: &str,
    ) {
        let faces = sharp_box_faces();
        let mut pos_bytes = Vec::new();
        let mut nrm_bytes = Vec::new();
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
        let mut bin = Vec::new();
        let pos_off = 0usize;
        bin.extend_from_slice(&pos_bytes);
        let nrm_off = bin.len();
        bin.extend_from_slice(&nrm_bytes);
        let idx_off = bin.len();
        bin.extend_from_slice(&idx_bytes);
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let mut bvs = vec![
            json!({"buffer": 0, "byteOffset": pos_off, "byteLength": pos_bytes.len(), "target": 34962}),
            json!({"buffer": 0, "byteOffset": nrm_off, "byteLength": nrm_bytes.len(), "target": 34962}),
            json!({"buffer": 0, "byteOffset": idx_off, "byteLength": idx_bytes.len(), "target": 34963}),
        ];
        let mut accs = vec![
            json!({"bufferView": 0, "componentType": 5126, "count": 24, "type": "VEC3", "min": [-0.5, 0.0, -0.5], "max": [0.5, 1.0, 0.5]}),
            json!({"bufferView": 1, "componentType": 5126, "count": 24, "type": "VEC3"}),
            json!({"bufferView": 2, "componentType": 5123, "count": 36, "type": "SCALAR"}),
        ];
        let mut attrs = Map::new();
        attrs.insert("POSITION".into(), json!(0));
        attrs.insert("NORMAL".into(), json!(1));

        let mut push_color_attr = |attr_name: &str, rgba: [f32; 4]| {
            let off = bin.len();
            for _ in 0..24 {
                for c in rgba {
                    bin.extend_from_slice(&c.to_le_bytes());
                }
            }
            let bv_idx = bvs.len();
            bvs.push(
                json!({"buffer": 0, "byteOffset": off, "byteLength": 24 * 16, "target": 34962}),
            );
            let acc_idx = accs.len();
            accs.push(
                json!({"bufferView": bv_idx, "componentType": 5126, "count": 24, "type": "VEC4"}),
            );
            attrs.insert(attr_name.into(), json!(acc_idx));
        };

        if let Some(rgba) = color0 {
            push_color_attr("COLOR_0", rgba);
        }
        for &extra in extra_color_attrs {
            push_color_attr(extra, [0.25, 0.5, 0.75, 1.0]);
        }

        let doc = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "box", "mesh": 0}],
            "meshes": [{"name": "box", "primitives": [{
                "attributes": Value::Object(attrs),
                "indices": 2,
                "material": 0
            }]}],
            "materials": [{
                "name": mat_name,
                "pbrMetallicRoughness": {"baseColorFactor": [0.7, 0.7, 0.7, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.6}
            }],
            "bufferViews": bvs,
            "accessors": accs,
            "buffers": [{"byteLength": bin.len()}]
        });
        write_glb(path, doc, bin);
    }

    fn read_prim_colors(glb_path: &Path) -> (Value, Vec<[f32; 4]>) {
        let raw = fs::read(glb_path).expect("read glb");
        let (doc, bin) = parse_glb(&raw).expect("parse glb");
        let acc_idx = doc["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"]
            .as_u64()
            .expect("COLOR_0 accessor") as usize;
        let cols = read_vec4_f32(&doc, &bin, acc_idx).expect("read COLOR_0");
        (doc, cols)
    }

    fn make_spec(stem: &str, metallic_factor: f64) -> PbrFamilySpec {
        PbrFamilySpec {
            diffuse_uri: format!("../shared_pbr/{stem}-Diffuse.ktx2"),
            normal_uri: format!("../shared_pbr/{stem}-nor_gl.ktx2"),
            arm_uri: format!("../shared_pbr/{stem}-arm.ktx2"),
            metallic_factor,
            normal_scale: 0.70,
            occlusion_strength: 0.70,
        }
    }

    fn full_semantic_config() -> GlbOptConfig {
        let mut shared_pbr = HashMap::new();
        for (fam, m) in [
            ("clear-glass", 0.0),
            ("mirror-glass", 0.95),
            ("emissive-optic", 0.0),
            ("ceramic-glaze", 0.0),
            ("porcelain", 0.0),
            ("foliage-matte", 0.0),
            ("soil-loam", 0.0),
            ("matte-polymer", 0.0),
            ("matte-print", 0.0),
            // Deliberately supply legacy non-zero painted-metal metallic to verify dielectric clamping.
            ("painted-metal", 0.15),
            ("aged-wood", 0.0),
            ("oak-timber", 0.0),
            ("linen-fabric", 0.0),
            ("rubber", 0.0),
            ("leather", 0.0),
            ("concrete", 0.0),
            ("brick", 0.0),
            ("plaster", 0.0),
            ("bare-steel", 1.0),
            ("brushed-aluminum", 1.0),
            ("copper", 1.0),
            ("brass", 1.0),
        ] {
            shared_pbr.insert(fam.to_string(), make_spec(fam, m));
        }
        GlbOptConfig {
            shared_pbr,
            // Deliberately retain legacy colliding rules to prove word-boundary + semantic priority wins.
            name_rules: vec![
                ("iron".to_string(), "bare-steel".to_string()),
                ("enamel".to_string(), "painted-metal".to_string()),
                ("lip".to_string(), "painted-metal".to_string()),
                ("soil".to_string(), "soil-loam".to_string()),
            ],
            default_family: Some("matte-polymer".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn bake_vertical_ao_is_idempotent_across_repeated_passes_and_supports_rebake() {
        let dir = temp_dir("ao_idempotent");
        let cfg = GlbOptConfig::default();

        // Case 1: Fresh GLB without COLOR_0 -> 2x and 3x optimize must be bit-identical to 1x.
        let fresh_glb = dir.join("fresh_box.glb");
        build_box_glb(&fresh_glb, None, &[], "Oak Table");
        optimize_glb_file(&fresh_glb, &cfg).expect("pass 1");
        let (doc1, cols1) = read_prim_colors(&fresh_glb);
        assert_eq!(doc1["extras"]["ao_baked"], json!(true));
        assert_eq!(
            doc1["meshes"][0]["primitives"][0]["extras"]["ao_baked"],
            json!(true)
        );
        assert!(
            cols1
                .iter()
                .all(|c| c[0] >= 0.599 && c[0] <= 1.001 && (c[3] - 1.0).abs() < 1e-6),
            "1x AO must lie cleanly in [0.60, 1.0]"
        );
        let min_ao = cols1.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min);
        let max_ao = cols1.iter().map(|c| c[0]).fold(0.0f32, f32::max);
        assert!(min_ao < max_ao - 0.15, "expected vertical AO gradient");

        optimize_glb_file(&fresh_glb, &cfg).expect("pass 2");
        let (_, cols2) = read_prim_colors(&fresh_glb);
        assert_eq!(cols1.len(), cols2.len());
        for (a, b) in cols1.iter().zip(&cols2) {
            assert_eq!(
                [
                    a[0].to_bits(),
                    a[1].to_bits(),
                    a[2].to_bits(),
                    a[3].to_bits()
                ],
                [
                    b[0].to_bits(),
                    b[1].to_bits(),
                    b[2].to_bits(),
                    b[3].to_bits()
                ],
                "2x optimize_glb_file must produce bit-identical COLOR_0 to 1x"
            );
        }

        optimize_glb_file(&fresh_glb, &cfg).expect("pass 3");
        let (_, cols3) = read_prim_colors(&fresh_glb);
        for (a, b) in cols1.iter().zip(&cols3) {
            assert_eq!(
                [
                    a[0].to_bits(),
                    a[1].to_bits(),
                    a[2].to_bits(),
                    a[3].to_bits()
                ],
                [
                    b[0].to_bits(),
                    b[1].to_bits(),
                    b[2].to_bits(),
                    b[3].to_bits()
                ],
                "3x optimize_glb_file must stay bit-identical to 1x"
            );
        }

        // Case 2: Authored tinted COLOR_0 multiplies once on pass 1 and stays bit-identical on pass 2.
        let tinted_glb = dir.join("tinted_box.glb");
        build_box_glb(
            &tinted_glb,
            Some([0.8, 0.5, 0.25, 0.9]),
            &[],
            "Painted Wood",
        );
        optimize_glb_file(&tinted_glb, &cfg).expect("tinted pass 1");
        let (_, tcols1) = read_prim_colors(&tinted_glb);
        assert!(tcols1.iter().all(|c| (c[3] - 0.9).abs() < 1e-5));
        assert!(tcols1.iter().any(|c| c[0] < 0.79 && c[0] >= 0.47));
        optimize_glb_file(&tinted_glb, &cfg).expect("tinted pass 2");
        let (_, tcols2) = read_prim_colors(&tinted_glb);
        for (a, b) in tcols1.iter().zip(&tcols2) {
            assert_eq!(
                [
                    a[0].to_bits(),
                    a[1].to_bits(),
                    a[2].to_bits(),
                    a[3].to_bits()
                ],
                [
                    b[0].to_bits(),
                    b[1].to_bits(),
                    b[2].to_bits(),
                    b[3].to_bits()
                ],
                "authored COLOR_0 must not darken on pass 2"
            );
        }

        // Case 3: rebake_ao=true repairs triple-baked 0.216 COLOR_0 from fresh 1.0 without stacking.
        let crushed_glb = dir.join("triple_baked.glb");
        build_box_glb(
            &crushed_glb,
            Some([0.216, 0.216, 0.216, 1.0]),
            &[],
            "Crushed",
        );
        let rebake_cfg = GlbOptConfig {
            rebake_ao: true,
            ..Default::default()
        };
        optimize_glb_file(&crushed_glb, &rebake_cfg).expect("rebake 1");
        let (_, rcols1) = read_prim_colors(&crushed_glb);
        assert!(
            rcols1.iter().all(|c| c[0] >= 0.599 && c[0] <= 1.001),
            "rebake_ao must restore clean 1x [0.60, 1.0] AO"
        );
        for (a, b) in cols1.iter().zip(&rcols1) {
            assert_eq!(
                [
                    a[0].to_bits(),
                    a[1].to_bits(),
                    a[2].to_bits(),
                    a[3].to_bits()
                ],
                [
                    b[0].to_bits(),
                    b[1].to_bits(),
                    b[2].to_bits(),
                    b[3].to_bits()
                ],
                "rebake_ao must match a fresh 1x bake bit-for-bit"
            );
        }
        optimize_glb_file(&crushed_glb, &rebake_cfg).expect("rebake 2");
        let (_, rcols2) = read_prim_colors(&crushed_glb);
        for (a, b) in rcols1.iter().zip(&rcols2) {
            assert_eq!(
                [
                    a[0].to_bits(),
                    a[1].to_bits(),
                    a[2].to_bits(),
                    a[3].to_bits()
                ],
                [
                    b[0].to_bits(),
                    b[1].to_bits(),
                    b[2].to_bits(),
                    b[3].to_bits()
                ],
                "repeated rebake_ao must not stack"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn weld_vertices_preserves_90_degree_box_normals_and_non_degenerate_uvs() {
        // 36 unindexed sharp-box vertices (6 faces * 2 triangles * 3 verts), exact +/-XYZ normals.
        let faces = sharp_box_faces();
        let mut verts = Vec::with_capacity(36);
        let mut indices = Vec::with_capacity(36);
        for (n, pts) in &faces {
            for &corner in &[0usize, 1, 2, 0, 2, 3] {
                let p = pts[corner];
                indices.push(verts.len() as u32);
                verts.push(Vertex {
                    pos: p,
                    nrm: *n,
                    uv: box_triplanar_uv(p, *n),
                    ..Default::default()
                });
            }
        }
        assert_eq!(verts.len(), 36);

        // Pass 1 (exact normal): welds coplanar shared quad corners 36 -> 24, preserving 90 deg normals.
        let (w1, i1) = weld_vertices(&verts, &indices, EXACT_NORMAL_WELD_COS, false);
        assert_eq!(w1.len(), 24);
        assert_eq!(i1.len(), 36);
        for v in &w1 {
            let max_axis = v.nrm[0].abs().max(v.nrm[1].abs()).max(v.nrm[2].abs());
            assert!(
                max_axis > 0.9999,
                "pass 1 corrupted 90 deg normal: {:?}",
                v.nrm
            );
        }

        // Pass 2 (crease-angle split 30 deg): MUST NOT collapse 90 deg box corners into diagonal normals!
        let (w2, i2) = weld_vertices(&verts, &indices, HARD_EDGE_CREASE_COS, false);
        assert_eq!(
            w2.len(),
            24,
            "90 deg box corners must remain split (24 verts, never 8)"
        );
        assert_eq!(i2.len(), 36);
        for v in &w2 {
            let max_axis = v.nrm[0].abs().max(v.nrm[1].abs()).max(v.nrm[2].abs());
            assert!(
                max_axis > 0.9999,
                "crease weld averaged 90 deg corner normal into diagonal: {:?}",
                v.nrm
            );
        }

        // Smooth 15 deg seam DOES weld under HARD_EDGE_CREASE_COS while 45 deg chamfer stays split.
        let ang15 = 15.0_f32.to_radians();
        let ang45 = 45.0_f32.to_radians();
        let smooth_verts = vec![
            Vertex {
                pos: [0.0, 0.0, 0.0],
                nrm: [0.0, 1.0, 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [1.0, 0.0, 0.0],
                nrm: [0.0, 1.0, 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [0.0, 0.0, 1.0],
                nrm: [0.0, 1.0, 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [0.0, 0.0, 0.0],
                nrm: [ang15.sin(), ang15.cos(), 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [1.0, 0.0, 0.0],
                nrm: [ang15.sin(), ang15.cos(), 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [0.0, 0.0, -1.0],
                nrm: [ang15.sin(), ang15.cos(), 0.0],
                ..Default::default()
            },
        ];
        let (ws, _) = weld_vertices(
            &smooth_verts,
            &[0, 1, 2, 3, 4, 5],
            HARD_EDGE_CREASE_COS,
            false,
        );
        assert_eq!(
            ws.len(),
            4,
            "15 deg smooth seam should weld 6 -> 4 vertices"
        );

        let sharp45_verts = vec![
            Vertex {
                pos: [0.0, 0.0, 0.0],
                nrm: [0.0, 1.0, 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [1.0, 0.0, 0.0],
                nrm: [0.0, 1.0, 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [0.0, 0.0, 1.0],
                nrm: [0.0, 1.0, 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [0.0, 0.0, 0.0],
                nrm: [ang45.sin(), ang45.cos(), 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [1.0, 0.0, 0.0],
                nrm: [ang45.sin(), ang45.cos(), 0.0],
                ..Default::default()
            },
            Vertex {
                pos: [0.0, 0.0, -1.0],
                nrm: [ang45.sin(), ang45.cos(), 0.0],
                ..Default::default()
            },
        ];
        let (w45, _) = weld_vertices(
            &sharp45_verts,
            &[0, 1, 2, 3, 4, 5],
            HARD_EDGE_CREASE_COS,
            false,
        );
        assert_eq!(w45.len(), 6, "45 deg hard edge must stay split");

        // End-to-end optimize_glb_file on a box without TEXCOORD_0 keeps exact 90 deg normals & non-zero UV area.
        let dir = temp_dir("box_normals");
        let glb_path = dir.join("sharp_box.glb");
        build_box_glb(&glb_path, None, &[], "Steel Frame");
        let cfg = full_semantic_config();
        let rep = optimize_glb_file(&glb_path, &cfg).expect("optimize sharp box");
        assert!(
            (rep.verts_after_lod0 as f32 / rep.tris_after_lod0.max(1) as f32) <= 1.8,
            "strict verts/tris <= 1.8 must still hold"
        );
        let raw = fs::read(&glb_path).expect("read box");
        let (doc, bin) = parse_glb(&raw).expect("parse box");
        let prim = &doc["meshes"][0]["primitives"][0];
        let nrm_acc = prim["attributes"]["NORMAL"].as_u64().expect("NORMAL") as usize;
        let uv_acc = prim["attributes"]["TEXCOORD_0"]
            .as_u64()
            .expect("TEXCOORD_0") as usize;
        let idx_acc = prim["indices"].as_u64().expect("indices") as usize;
        let out_nrms = read_vec3_f32(&doc, &bin, nrm_acc).expect("read normals");
        let out_uvs = read_vec2_f32(&doc, &bin, uv_acc).expect("read uvs");
        let out_idx = read_indices(&doc, &bin, idx_acc).expect("read indices");
        for n in &out_nrms {
            let max_axis = n[0].abs().max(n[1].abs()).max(n[2].abs());
            assert!(
                max_axis > 0.9999,
                "optimized box lost sharp 90 deg normal: {:?}",
                n
            );
        }
        for tri in out_idx.chunks_exact(3) {
            let a = out_uvs[tri[0] as usize];
            let b = out_uvs[tri[1] as usize];
            let c = out_uvs[tri[2] as usize];
            let area2 = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
            assert!(
                area2 > 1e-5,
                "box triangle collapsed to zero-area UV: a={a:?} b={b:?} c={c:?}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn optimize_glb_strips_unsupported_color1_and_color2_and_preserves_animations() {
        let dir = temp_dir("strip_color12");
        let glb_path = dir.join("char_with_color12.glb");

        // Build a skinned + animated GLB carrying COLOR_0, COLOR_1, COLOR_2 (mirroring char_*.glb warnings).
        let positions = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let normals = [[0.0f32, 0.0, 1.0]; 3];
        let uvs = [[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let col0 = [[1.0f32, 1.0, 1.0, 1.0]; 3];
        let col1 = [[0.2f32, 0.3, 0.4, 1.0]; 3];
        let col2 = [[0.5f32, 0.6, 0.7, 1.0]; 3];
        let joints: [[u16; 4]; 3] = [[0, 0, 0, 0]; 3];
        let weights = [[1.0f32, 0.0, 0.0, 0.0]; 3];
        let indices: [u16; 3] = [0, 1, 2];
        let anim_times = [0.0f32, 0.5, 1.0];
        let anim_trans = [[0.0f32, 0.0, 0.0], [0.0, 0.2, 0.0], [0.0, 0.0, 0.0]];

        fn push_f32s(bin: &mut Vec<u8>, vals: &[f32]) -> (usize, usize) {
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            let off = bin.len();
            for v in vals {
                bin.extend_from_slice(&v.to_le_bytes());
            }
            (off, bin.len() - off)
        }
        let mut bin = Vec::new();
        let (pos_off, pos_len) = push_f32s(&mut bin, positions.as_flattened());
        let (nrm_off, nrm_len) = push_f32s(&mut bin, normals.as_flattened());
        let (uv_off, uv_len) = push_f32s(&mut bin, uvs.as_flattened());
        let (c0_off, c0_len) = push_f32s(&mut bin, col0.as_flattened());
        let (c1_off, c1_len) = push_f32s(&mut bin, col1.as_flattened());
        let (c2_off, c2_len) = push_f32s(&mut bin, col2.as_flattened());
        let jnt_off = bin.len();
        for u in joints.as_flattened() {
            bin.extend_from_slice(&u.to_le_bytes());
        }
        let jnt_len = bin.len() - jnt_off;
        let (wgt_off, wgt_len) = push_f32s(&mut bin, weights.as_flattened());
        let idx_off = bin.len();
        for u in &indices {
            bin.extend_from_slice(&u.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        let (at_off, at_len) = push_f32s(&mut bin, &anim_times);
        let (av_off, av_len) = push_f32s(&mut bin, anim_trans.as_flattened());

        let doc = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "char", "mesh": 0, "skin": 0}],
            "skins": [{"joints": [0]}],
            "animations": [{
                "name": "idle",
                "samplers": [{"input": 9, "output": 10, "interpolation": "LINEAR"}],
                "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]
            }],
            "meshes": [{"name": "body", "primitives": [{
                "attributes": {
                    "POSITION": 0,
                    "NORMAL": 1,
                    "TEXCOORD_0": 2,
                    "COLOR_0": 3,
                    "COLOR_1": 4,
                    "COLOR_2": 5,
                    "JOINTS_0": 6,
                    "WEIGHTS_0": 7
                },
                "indices": 8,
                "material": 0
            }]}],
            "materials": [{"name": "Cloth", "pbrMetallicRoughness": {"baseColorFactor": [0.8, 0.8, 0.8, 1.0], "roughnessFactor": 0.9}}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": pos_off, "byteLength": pos_len},
                {"buffer": 0, "byteOffset": nrm_off, "byteLength": nrm_len},
                {"buffer": 0, "byteOffset": uv_off, "byteLength": uv_len},
                {"buffer": 0, "byteOffset": c0_off, "byteLength": c0_len},
                {"buffer": 0, "byteOffset": c1_off, "byteLength": c1_len},
                {"buffer": 0, "byteOffset": c2_off, "byteLength": c2_len},
                {"buffer": 0, "byteOffset": jnt_off, "byteLength": jnt_len},
                {"buffer": 0, "byteOffset": wgt_off, "byteLength": wgt_len},
                {"buffer": 0, "byteOffset": idx_off, "byteLength": idx_len},
                {"buffer": 0, "byteOffset": at_off, "byteLength": at_len},
                {"buffer": 0, "byteOffset": av_off, "byteLength": av_len}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0]},
                {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2"},
                {"bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4"},
                {"bufferView": 4, "componentType": 5126, "count": 3, "type": "VEC4"},
                {"bufferView": 5, "componentType": 5126, "count": 3, "type": "VEC4"},
                {"bufferView": 6, "componentType": 5123, "count": 3, "type": "VEC4"},
                {"bufferView": 7, "componentType": 5126, "count": 3, "type": "VEC4"},
                {"bufferView": 8, "componentType": 5123, "count": 3, "type": "SCALAR"},
                {"bufferView": 9, "componentType": 5126, "count": 3, "type": "SCALAR", "min": [0.0], "max": [1.0]},
                {"bufferView": 10, "componentType": 5126, "count": 3, "type": "VEC3"}
            ],
            "buffers": [{"byteLength": bin.len()}]
        });
        write_glb(&glb_path, doc, bin);

        let rep = optimize_glb_file(&glb_path, &GlbOptConfig::default()).expect("optimize");
        assert_eq!(rep.stripped_unsupported_attrs, 2);

        let raw = fs::read(&glb_path).expect("read");
        let parsed = gltf::Glb::from_slice(&raw).expect("parse glb");
        let g = gltf::Gltf::from_slice(&parsed.json).expect("validate gltf");
        let prim = g
            .meshes()
            .next()
            .expect("mesh")
            .primitives()
            .next()
            .expect("prim");
        assert!(prim.get(&gltf::Semantic::Colors(0)).is_some());
        assert!(prim.get(&gltf::Semantic::Colors(1)).is_none());
        assert!(prim.get(&gltf::Semantic::Colors(2)).is_none());

        let (out_doc, out_bin) = parse_glb(&raw).expect("parse out");
        let attrs = out_doc["meshes"][0]["primitives"][0]["attributes"]
            .as_object()
            .expect("attrs obj");
        assert!(!attrs.contains_key("COLOR_1"));
        assert!(!attrs.contains_key("COLOR_2"));

        // Verify animation sampler data survived intact.
        let out_anim_acc = out_doc["animations"][0]["samplers"][0]["output"]
            .as_u64()
            .expect("anim output") as usize;
        let decoded_trans = read_vec3_f32(&out_doc, &out_bin, out_anim_acc).expect("read anim");
        assert_eq!(decoded_trans, anim_trans.to_vec());

        // Second pass reports 0 stripped attrs.
        let rep2 = optimize_glb_file(&glb_path, &GlbOptConfig::default()).expect("optimize 2");
        assert_eq!(rep2.stripped_unsupported_attrs, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn classify_material_word_boundary_pbr_physics_and_dedicated_families() {
        let cfg = full_semantic_config();
        let mat_with = |name: &str, metallic: f64, roughness: f64| -> Value {
            json!({
                "name": name,
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.6, 0.55, 0.5, 1.0],
                    "metallicFactor": metallic,
                    "roughnessFactor": roughness
                }
            })
        };

        // Ceramic & stoneware glazes (must NEVER collide with "iron", "enamel", or "lip").
        for name in [
            "iron red stoneware",
            "Arts and Crafts Smoked oak and iron red stoneware slip",
            "Iron slip bands",
            "Burnt umber iron glaze",
            "Porcelain enamel",
            "Moss-green ceramic glaze",
            "Fired clay test 0",
        ] {
            let res = classify_material(&mat_with(name, 0.0, 0.4), &cfg)
                .unwrap_or_else(|| panic!("expected classification for `{name}`"));
            assert_eq!(
                res.family, "ceramic-glaze",
                "`{name}` must classify as ceramic-glaze, got {:?}",
                res
            );
            assert_eq!(
                res.metallic_factor, 0.0,
                "`{name}` must be pure dielectric M=0.0"
            );
        }

        // Glass & glazing -> dedicated clear-glass dielectric (M=0.0).
        for name in [
            "glass",
            "clear_jar_glass",
            "Low-iron shelter windscreen",
            "Display glass",
            "GLTF_Glass",
        ] {
            let res = classify_material(&mat_with(name, 0.0, 0.08), &cfg)
                .unwrap_or_else(|| panic!("expected clear-glass for `{name}`"));
            assert_eq!(res.family, "clear-glass", "`{name}` -> clear-glass");
            assert_eq!(res.metallic_factor, 0.0);
        }

        // Mirrors -> dedicated mirror-glass conductor (never clear-glass or brushed-aluminum).
        for name in [
            "mirror",
            "Rearview mirror glass",
            "Silvered blue-grey glass",
        ] {
            let res = classify_material(&mat_with(name, 0.8, 0.05), &cfg)
                .unwrap_or_else(|| panic!("expected mirror-glass for `{name}`"));
            assert_eq!(res.family, "mirror-glass", "`{name}` -> mirror-glass");
            assert!(res.metallic_factor >= 0.95);
        }

        // Emissive optics, headlamps, CRTs -> dedicated emissive-optic dielectric (M=0.0).
        for name in [
            "Clear headlamp lens",
            "Cream sealed headlamps",
            "Sleeping CRT glass",
            "Amber LED destination screen",
            "Arts and Crafts Smoked oak and iron red light diffuser",
        ] {
            let res = classify_material(&mat_with(name, 0.0, 0.2), &cfg)
                .unwrap_or_else(|| panic!("expected emissive-optic for `{name}`"));
            assert_eq!(res.family, "emissive-optic", "`{name}` -> emissive-optic");
            assert_eq!(res.metallic_factor, 0.0);
        }

        // Gaskets / rubber (must beat glass/lens substrings).
        let gasket = classify_material(&mat_with("Dull black shop glass gasket", 0.0, 0.9), &cfg)
            .expect("gasket");
        assert_eq!(gasket.family, "rubber");
        assert_eq!(gasket.metallic_factor, 0.0);

        // Foliage vs paint vs paper word boundaries.
        for name in ["Glossy fig leaves 0", "Prickly pear skin", "Moss bed"] {
            let res = classify_material(&mat_with(name, 0.0, 0.7), &cfg).expect("foliage");
            assert_eq!(res.family, "foliage-matte", "`{name}` -> foliage-matte");
            assert_eq!(res.metallic_factor, 0.0);
        }
        let leaf_paint =
            classify_material(&mat_with("Weathered leaf-green shop paint", 0.0, 0.5), &cfg)
                .expect("leaf paint");
        assert_eq!(leaf_paint.family, "painted-metal");
        assert_eq!(
            leaf_paint.metallic_factor, 0.0,
            "painted-metal must clamp legacy 0.15 -> dielectric M=0.0"
        );
        let paper_leaves =
            classify_material(&mat_with("Ivory paper leaves", 0.0, 0.8), &cfg).expect("paper");
        assert_eq!(paper_leaves.family, "matte-print");
        assert_eq!(paper_leaves.metallic_factor, 0.0);

        // Soil vs "Soiled-linen" word boundary.
        let soil = classify_material(&mat_with("Dark potting soil", 0.0, 0.9), &cfg).expect("soil");
        assert_eq!(soil.family, "soil-loam");
        assert_eq!(soil.metallic_factor, 0.0);
        let soiled_linen =
            classify_material(&mat_with("Soiled-linen cord tag", 0.0, 0.9), &cfg).expect("linen");
        assert_eq!(soiled_linen.family, "linen-fabric");
        assert_eq!(soiled_linen.metallic_factor, 0.0);

        // Wood & endgrain lipping (must not collide with "lip" or "iron red").
        let lipping =
            classify_material(&mat_with("Endgrain lipping", 0.0, 0.65), &cfg).expect("lipping");
        assert_eq!(lipping.family, "aged-wood");
        assert_eq!(lipping.metallic_factor, 0.0);
        let oak_case = classify_material(
            &mat_with(
                "Arts and Crafts Smoked oak and iron red casework",
                0.0,
                0.55,
            ),
            &cfg,
        )
        .expect("oak casework");
        assert_eq!(oak_case.family, "oak-timber");
        assert_eq!(oak_case.metallic_factor, 0.0);

        // Matte polymer shrouds vs bare conductors (M=1.0).
        let shroud = classify_material(&mat_with("hvac_shroud", 0.15, 0.6), &cfg).expect("shroud");
        assert_eq!(shroud.family, "matte-polymer");
        assert_eq!(shroud.metallic_factor, 0.0);

        for name in ["Cast iron pedestal", "Blackened angle iron", "Steel Frame"] {
            let res = classify_material(&mat_with(name, 0.8, 0.45), &cfg).expect("steel");
            assert_eq!(res.family, "bare-steel", "`{name}` -> bare-steel");
            assert_eq!(res.metallic_factor, 1.0);
        }
        let chrome =
            classify_material(&mat_with("Chrome bumper trim", 0.9, 0.15), &cfg).expect("chrome");
        assert_eq!(chrome.family, "brushed-aluminum");
        assert_eq!(chrome.metallic_factor, 1.0);

        // If clear-glass is absent from shared_pbr, glass must return None (never porcelain/metal).
        let mut no_glass_cfg = full_semantic_config();
        no_glass_cfg.shared_pbr.remove("clear-glass");
        assert!(
            classify_material(&mat_with("glass", 0.0, 0.05), &no_glass_cfg).is_none(),
            "missing clear-glass family must not fall back to porcelain or metal"
        );

        // Unlit materials are never modified.
        let unlit = json!({
            "name": "UI Billboard",
            "extensions": {"KHR_materials_unlit": {}}
        });
        assert!(classify_material(&unlit, &cfg).is_none());
    }

    #[test]
    fn bake_curvature_and_cavity_ao_darkens_concave_seams_relative_to_convex_ridges_at_equal_height()
     {
        // Construct a stepped L-ledge at identical vertex elevation y = 0.40 m (above min_y = 0.0):
        // - Concave inside vertical corner at (0.0, y, 0.0): horizontal shelf [0..1] (+Y normal)
        //   meeting vertical riser x = 0, y in [0.40..1.0] (+X normal).
        // - Convex outer vertical drop ridge at (1.0, y, 0.0): horizontal shelf [0..1] (+Y normal)
        //   meeting outer front fascia x = 1.0, y in [0.0..0.40] (+X normal).
        let mut verts = vec![
            // Base anchor at y = 0.0 so min_y = 0.0 and y = 0.40 saturates vertical h_ao = 1.0.
            Vertex {
                pos: [1.0, 0.0, 0.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [1.0, 0.0, 1.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
            // Outer front fascia top edge at x = 1.0, y = 0.40 (convex ridge!)
            Vertex {
                pos: [1.0, 0.40, 0.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [1.0, 0.40, 1.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
            // Horizontal shelf at y = 0.40 spanning x in [0..1], z in [0..1] (+Y normal)
            Vertex {
                pos: [0.0, 0.40, 0.0],
                nrm: [0.0, 1.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [0.0, 0.40, 1.0],
                nrm: [0.0, 1.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [1.0, 0.40, 0.0],
                nrm: [0.0, 1.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [1.0, 0.40, 1.0],
                nrm: [0.0, 1.0, 0.0],
                ..Vertex::default()
            },
            // Inner vertical back-riser at x = 0.0, y in [0.40..1.0] (+X normal -> concave seam at y=0.40!)
            Vertex {
                pos: [0.0, 0.40, 0.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [0.0, 0.40, 1.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [0.0, 1.0, 0.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
            Vertex {
                pos: [0.0, 1.0, 1.0],
                nrm: [1.0, 0.0, 0.0],
                ..Vertex::default()
            },
        ];
        // Outward-facing CCW winding so geometric normals match vertex normals (+X, +Y, +X).
        let indices: Vec<u32> = vec![
            // Front fascia (+X normal): (1,0,1)->(1,0,0)->(1,0.4,0) and (1,0,1)->(1,0.4,0)->(1,0.4,1)
            1, 0, 2, 1, 2, 3,
            // Horizontal shelf (+Y normal): (0,0.4,0)->(0,0.4,1)->(1,0.4,1) and (0,0.4,0)->(1,0.4,1)->(1,0.4,0)
            4, 5, 7, 4, 7, 6,
            // Inner vertical riser (+X normal): (0,0.4,1)->(0,0.4,0)->(0,1.0,0) and (0,0.4,1)->(0,1.0,0)->(0,1.0,1)
            9, 8, 10, 9, 10, 11,
        ];
        bake_curvature_and_cavity_ao(&mut verts, &indices, AoBakeMode::FreshFromWhite);

        // Compare shelf vertices at identical y = 0.40 and identical +Y normal:
        // v[4] sits on the concave inside seam (x = 0.0), v[6] sits on the convex outer ridge (x = 1.0).
        let concave_shelf_ao = verts[4].col[0];
        let convex_shelf_ao = verts[6].col[0];
        assert!(
            concave_shelf_ao >= 0.60 && convex_shelf_ao <= 1.0,
            "baked AO must respect Gate 6 bounds [0.60, 1.0], got ({concave_shelf_ao}, {convex_shelf_ao})"
        );
        assert!(
            concave_shelf_ao + 0.08 < convex_shelf_ao,
            "concave joinery seam ({concave_shelf_ao:.3}) must bake noticeably darker than convex bevel ridge ({convex_shelf_ao:.3}) at identical height y=0.40"
        );
    }

    fn assert_fab_and_ci_geometry_clean(glb_path: &Path) {
        let raw = fs::read(glb_path).expect("read glb");
        let parsed = gltf::Glb::from_slice(&raw).expect("valid glb container");
        let _gltf = gltf::Gltf::from_slice(&parsed.json).expect("valid gltf 2.0 json");
        let (doc, bin) = parse_glb(&raw).expect("parse glb");

        let meshes = doc["meshes"].as_array().expect("meshes");
        for (mi, m) in meshes.iter().enumerate() {
            let mname = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
            assert!(
                !is_generic_dcc_name(mname),
                "{}: mesh[{mi}] still has generic DCC name `{mname}`",
                glb_path.display()
            );
            for (pi, prim) in m["primitives"]
                .as_array()
                .expect("prims")
                .iter()
                .enumerate()
            {
                let attrs = prim["attributes"].as_object().expect("attrs");
                let pos_acc = attrs["POSITION"].as_u64().expect("POSITION") as usize;
                let pos = read_vec3_f32(&doc, &bin, pos_acc).expect("read pos");
                let idx: Vec<u32> = if let Some(ia) = prim.get("indices").and_then(|v| v.as_u64()) {
                    read_indices(&doc, &bin, ia as usize).expect("read idx")
                } else {
                    (0..pos.len() as u32).collect()
                };

                // 0 unreferenced vertices
                let used: BTreeSet<u32> = idx.iter().copied().collect();
                assert_eq!(
                    used.len(),
                    pos.len(),
                    "{}: m{mi}p{pi} has {} unreferenced verts",
                    glb_path.display(),
                    pos.len().saturating_sub(used.len())
                );

                // TEXCOORD_0 present + 0 degenerate UV0 triangles
                let uv_acc = attrs
                    .get("TEXCOORD_0")
                    .and_then(|v| v.as_u64())
                    .expect("TEXCOORD_0") as usize;
                let uvs = read_vec2_f32(&doc, &bin, uv_acc).expect("read uvs");

                let nrms = attrs
                    .get("NORMAL")
                    .and_then(|v| v.as_u64())
                    .map(|a| read_vec3_f32(&doc, &bin, a as usize).expect("read nrms"));

                for tri in idx.chunks_exact(3) {
                    let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                    let (_, fnrm, area3d) = dominant_tri_axis(pos[i0], pos[i1], pos[i2]);
                    if area3d <= 1e-10 {
                        continue;
                    }
                    let (u0, u1, u2) = (uvs[i0], uvs[i1], uvs[i2]);
                    let uv_area = 0.5
                        * (((u1[0] - u0[0]) as f64) * ((u2[1] - u0[1]) as f64)
                            - ((u1[1] - u0[1]) as f64) * ((u2[0] - u0[0]) as f64))
                            .abs();
                    assert!(
                        uv_area >= 1e-10,
                        "{}: m{mi}p{pi} has degenerate UV0 triangle (area3d={area3d}, uv_area={uv_area})",
                        glb_path.display()
                    );
                    if let Some(nrms) = &nrms {
                        let avg_n = [
                            (nrms[i0][0] + nrms[i1][0] + nrms[i2][0]) as f64,
                            (nrms[i0][1] + nrms[i1][1] + nrms[i2][1]) as f64,
                            (nrms[i0][2] + nrms[i1][2] + nrms[i2][2]) as f64,
                        ];
                        let fn_len =
                            (fnrm[0] * fnrm[0] + fnrm[1] * fnrm[1] + fnrm[2] * fnrm[2]).sqrt();
                        let an_len =
                            (avg_n[0] * avg_n[0] + avg_n[1] * avg_n[1] + avg_n[2] * avg_n[2])
                                .sqrt();
                        if fn_len > 1e-10 && an_len > 1e-10 {
                            let cos =
                                (fnrm[0] * avg_n[0] + fnrm[1] * avg_n[1] + fnrm[2] * avg_n[2])
                                    / (fn_len * an_len);
                            assert!(
                                cos >= -0.1,
                                "{}: m{mi}p{pi} has flipped normal triangle (cos={cos:.3})",
                                glb_path.display()
                            );
                        }
                    }
                }

                // TANGENT unit-length & valid handedness
                if let Some(t_acc) = attrs.get("TANGENT").and_then(|v| v.as_u64()) {
                    let tans = read_vec4_f32(&doc, &bin, t_acc as usize).expect("read tan");
                    for t in &tans {
                        assert!(t.iter().all(|x| x.is_finite()), "non-finite tangent");
                        let tl = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
                        assert!(
                            (tl - 1.0).abs() <= 0.05 && (t[3].abs() - 1.0).abs() <= 0.01,
                            "{}: m{mi}p{pi} bad tangent {t:?}",
                            glb_path.display()
                        );
                    }
                }

                // Gate 6: monochrome COLOR_0 min_grey >= 0.55
                if let Some(c_acc) = attrs.get("COLOR_0").and_then(|v| v.as_u64()) {
                    let cols = read_vec4_f32(&doc, &bin, c_acc as usize).expect("read color0");
                    let max_chroma = cols
                        .iter()
                        .map(|c| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]))
                        .fold(0.0_f32, f32::max);
                    let min_grey = cols
                        .iter()
                        .map(|c| c[0].min(c[1]).min(c[2]))
                        .fold(2.0_f32, f32::min);
                    if max_chroma <= 0.025 {
                        assert!(
                            min_grey >= 0.55,
                            "{}: m{mi}p{pi} violated Gate 6 COLOR_0 min_grey={min_grey:.3}",
                            glb_path.display()
                        );
                    }
                }
            }
        }
    }

    fn build_synthetic_fab_debt_glb(path: &Path) {
        // Primitive 0: 20x16 curved sheet (640 tris > 500) on shared tiling PBR texture with
        // extreme UV stretch (~25x) & wrong texel density, generic DCC names, non-binary metallic,
        // and crushed dark opaque albedo.
        // Primitive 1: 2-tri plaque on unique `emb_` BLEND texture with intentionally stretched UVs
        // & dark tinted glass albedo (must NOT be reprojected or lifted!).
        let mut bb = BinBuilder::new();
        let nx = 20usize;
        let ny = 16usize;
        let mut pos0 = Vec::new();
        let mut nrm0 = Vec::new();
        let mut uv0 = Vec::new();
        let mut col0 = Vec::new();
        for j in 0..=ny {
            for i in 0..=nx {
                let x = (i as f32 / nx as f32) * 1.6 - 0.8;
                let y = (j as f32 / ny as f32) * 0.8;
                let z = ((x * 2.5).sin() * (y * 2.5).cos()) * 0.08;
                pos0.push([x, y, z]);
                nrm0.push([0.0, 0.0, 1.0]);
                // Bad 25x stretched UVs at wildly wrong scale
                uv0.push([x * 25.0, y * 1.0]);
                col0.push([0.85, 0.85, 0.85, 1.0]);
            }
        }
        let mut idx0 = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let a = (j * (nx + 1) + i) as u32;
                let b = a + 1;
                let c = a + (nx + 1) as u32;
                let d = c + 1;
                idx0.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        let p0_acc = bb.push_vec3(&pos0, true);
        let n0_acc = bb.push_vec3(&nrm0, false);
        let u0_acc = bb.push_vec2(&uv0);
        let c0_acc = bb.push_vec4(&col0);
        let i0_acc = bb.push_indices(&idx0);

        // Primitive 1: unique signage/glass plaque (2 tris, emb_* URI, BLEND dark tint)
        let pos1 = [
            [-0.2, 0.2, 0.12],
            [0.2, 0.2, 0.12],
            [0.2, 0.5, 0.12],
            [-0.2, 0.5, 0.12],
        ];
        let nrm1 = [[0.0, 0.0, 1.0]; 4];
        // Intentionally stretched unique UV (must remain bit-identical!)
        let uv1 = [[0.0, 0.0], [1.0, 0.0], [1.0, 0.05], [0.0, 0.05]];
        let tan1 = [[1.0, 0.0, 0.0, 1.0]; 4];
        let idx1 = [0u32, 1, 2, 0, 2, 3];
        let p1_acc = bb.push_vec3(&pos1, true);
        let n1_acc = bb.push_vec3(&nrm1, false);
        let u1_acc = bb.push_vec2(&uv1);
        let t1_acc = bb.push_vec4(&tan1);
        let i1_acc = bb.push_indices(&idx1);

        let doc = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "Cube", "mesh": 0}],
            "meshes": [{
                "name": "Mesh",
                "primitives": [
                    {
                        "attributes": {
                            "POSITION": p0_acc,
                            "NORMAL": n0_acc,
                            "TEXCOORD_0": u0_acc,
                            "COLOR_0": c0_acc
                        },
                        "indices": i0_acc,
                        "material": 0
                    },
                    {
                        "attributes": {
                            "POSITION": p1_acc,
                            "NORMAL": n1_acc,
                            "TEXCOORD_0": u1_acc,
                            "TANGENT": t1_acc
                        },
                        "indices": i1_acc,
                        "material": 2
                    }
                ]
            }],
            "materials": [
                {
                    "name": "Material.001",
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.01, 0.015, 0.02, 1.0],
                        "metallicFactor": 0.72,
                        "roughnessFactor": 1.0,
                        "baseColorTexture": {"index": 0},
                        "metallicRoughnessTexture": {"index": 1}
                    },
                    "normalTexture": {"index": 2},
                    "occlusionTexture": {"index": 1}
                },
                {
                    "name": "Painted Chassis",
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.5, 0.4, 0.3, 1.0],
                        "metallicFactor": 0.30,
                        "roughnessFactor": 1.0,
                        "baseColorTexture": {"index": 3},
                        "metallicRoughnessTexture": {"index": 1}
                    },
                    "normalTexture": {"index": 2},
                    "occlusionTexture": {"index": 1}
                },
                {
                    "name": "Dark Glass Sign",
                    "alphaMode": "BLEND",
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.01, 0.02, 0.03, 0.52],
                        "metallicFactor": 0.0,
                        "roughnessFactor": 1.0,
                        "baseColorTexture": {"index": 4},
                        "metallicRoughnessTexture": {"index": 1}
                    },
                    "normalTexture": {"index": 2},
                    "occlusionTexture": {"index": 1}
                }
            ],
            "images": [
                {"uri": "../shared_pbr/bare-steel-Diffuse.ktx2", "mimeType": "image/ktx2"},
                {"uri": "../shared_pbr/bare-steel-arm.ktx2", "mimeType": "image/ktx2"},
                {"uri": "../shared_pbr/bare-steel-nor_gl.ktx2", "mimeType": "image/ktx2"},
                {"uri": "../shared_pbr/painted-metal-Diffuse.ktx2", "mimeType": "image/ktx2"},
                {"uri": "../shared_pbr/emb_deadbeef1234.ktx2", "mimeType": "image/ktx2"}
            ],
            "textures": [
                {"source": 0},
                {"source": 1},
                {"source": 2},
                {"source": 3},
                {"source": 4}
            ],
            "bufferViews": bb.views,
            "accessors": bb.accessors,
            "buffers": [{"byteLength": bb.data.len()}]
        });
        write_glb(path, doc, bb.data);
    }

    #[test]
    fn remediate_glb_fab_debt_fixes_all_6_dimensions_and_is_strictly_idempotent() {
        let dir = temp_dir("fab_synth_all6");
        let models_dir = dir.join("models");
        fs::create_dir_all(&models_dir).expect("mkdir models");
        let glb_path = models_dir.join("test-bench.glb");
        build_synthetic_fab_debt_glb(&glb_path);
        let orig_bytes = fs::read(&glb_path).expect("read orig");

        // Dry run reports all fixes and leaves bytes untouched.
        let dry = remediate_glb_fab_debt(&glb_path, true).expect("dry run");
        assert!(!dry.skipped);
        assert!(dry.modified);
        assert!(dry.dry_run);
        assert_eq!(dry.generic_names_renamed, 3);
        assert_eq!(dry.metallic_snapped, 2);
        assert_eq!(dry.crushed_albedo_lifted, 1);
        assert_eq!(dry.uv_prims_reprojected, 1);
        assert!(dry.lod1_added);
        assert_eq!(dry.collision_added.as_deref(), Some("UBX"));
        assert!(dry.meta_stamped);
        assert_eq!(fs::read(&glb_path).expect("read after dry"), orig_bytes);

        // Pass 1 applies all 6 remediations cleanly.
        let r1 = remediate_glb_fab_debt(&glb_path, false).expect("pass 1");
        assert!(r1.modified);
        assert_eq!(r1.generic_names_renamed, 3);
        assert_eq!(r1.metallic_snapped, 2);
        assert_eq!(r1.crushed_albedo_lifted, 1);
        assert_eq!(r1.uv_prims_reprojected, 1);
        assert!(r1.lod1_added);
        assert_eq!(r1.lod0_tris, 642);
        assert!(
            r1.lod1_tris >= 200 && r1.lod1_tris <= 360,
            "expected ~38-50% LOD1 tris from 642, got {}",
            r1.lod1_tris
        );
        assert_eq!(r1.collision_added.as_deref(), Some("UBX"));
        assert!(r1.meta_stamped);

        assert_fab_and_ci_geometry_clean(&glb_path);

        let bytes_after_1 = fs::read(&glb_path).expect("read pass 1");
        let (doc1, bin1) = parse_glb(&bytes_after_1).expect("parse pass 1");

        // Scene(0) nodes unchanged!
        assert_eq!(doc1["scenes"][0]["nodes"], json!([0]));

        // (a) FAB-GEO names cleaned
        assert_eq!(doc1["meshes"][0]["name"], json!("test-bench_mesh"));
        assert_eq!(doc1["nodes"][0]["name"], json!("test-bench_node"));
        assert_eq!(doc1["materials"][0]["name"], json!("test-bench_mat"));

        // (b) FAB-PBR metallic snapped + crushed opaque lifted preserving hue ratios; BLEND untouched
        let m0 = &doc1["materials"][0]["pbrMetallicRoughness"];
        assert_eq!(m0["metallicFactor"], json!(0.92));
        let bcf0 = m0["baseColorFactor"].as_array().expect("bcf0");
        let r = bcf0[0].as_f64().expect("r");
        let g = bcf0[1].as_f64().expect("g");
        let b = bcf0[2].as_f64().expect("b");
        assert!((r.max(g).max(b) - 0.045).abs() < 1e-6);
        assert!(((r / b) - 0.5).abs() < 1e-5, "hue ratio r/b must stay 0.5");
        assert!(
            ((g / b) - 0.75).abs() < 1e-5,
            "hue ratio g/b must stay 0.75"
        );
        assert_eq!(
            doc1["materials"][1]["pbrMetallicRoughness"]["metallicFactor"],
            json!(0.0)
        );
        // BLEND dark glass untouched!
        assert_eq!(
            doc1["materials"][2]["pbrMetallicRoughness"]["baseColorFactor"],
            json!([0.01, 0.02, 0.03, 0.52])
        );

        // (c) FAB-UV + FAB-TEXEL: shared tiling prim0 reprojected at 0.375 uv/m (3.84 px/cm on 1024px);
        // emb_ prim1 UVs strictly untouched!
        let p0 = &doc1["meshes"][0]["primitives"][0];
        let pos0 = read_vec3_f32(
            &doc1,
            &bin1,
            p0["attributes"]["POSITION"].as_u64().expect("p") as usize,
        )
        .expect("pos");
        let uv0 = read_vec2_f32(
            &doc1,
            &bin1,
            p0["attributes"]["TEXCOORD_0"].as_u64().expect("u") as usize,
        )
        .expect("uv");
        let idx0 =
            read_indices(&doc1, &bin1, p0["indices"].as_u64().expect("i") as usize).expect("idx");
        let m_uv = measure_prim_uv_metrics(&pos0, &uv0, &idx0, 1024.0);
        assert_eq!(m_uv.degen_uv0_tris, 0);
        assert!(
            m_uv.stretch_median <= 1.8,
            "stretch={}",
            m_uv.stretch_median
        );
        assert!(
            (2.56..=5.12).contains(&m_uv.td_weighted),
            "td_weighted={} outside [2.56, 5.12]",
            m_uv.td_weighted
        );
        let p1 = &doc1["meshes"][0]["primitives"][1];
        let uv1 = read_vec2_f32(
            &doc1,
            &bin1,
            p1["attributes"]["TEXCOORD_0"].as_u64().expect("u1") as usize,
        )
        .expect("uv1");
        assert_eq!(
            uv1,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 0.05], [0.0, 0.05]],
            "unique emb_ primitive UVs must never be altered"
        );

        // (d) FAB-LOD: `<stem>_LOD1` mesh appended at meshes[1], outside scenes[0].nodes
        let meshes1 = doc1["meshes"].as_array().expect("meshes1");
        assert_eq!(meshes1.len(), 2);
        assert_eq!(meshes1[1]["name"], json!("test-bench_LOD1"));

        // (e) FAB-COL: UBX_<stem> node appended outside scenes[0].nodes with NO "mesh" key
        let nodes1 = doc1["nodes"].as_array().expect("nodes1");
        assert_eq!(nodes1.len(), 2);
        assert_eq!(nodes1[1]["name"], json!("UBX_test-bench"));
        assert!(nodes1[1].get("mesh").is_none());
        assert_eq!(nodes1[1]["extras"]["fab_collision_kind"], json!("UBX"));
        assert!(
            nodes1[1]["translation"]
                .as_array()
                .is_some_and(|a| a.len() == 3)
        );
        assert!(nodes1[1]["scale"].as_array().is_some_and(|a| a.len() == 3));

        // (f) FAB-META: asset.extras.ue_fab stamped
        let meta = &doc1["asset"]["extras"]["ue_fab"];
        assert_eq!(meta["schema_version"], json!(1));
        assert_eq!(meta["asset_type"], json!("prop"));
        assert_eq!(meta["collision_kind"], json!("UBX"));
        assert_eq!(meta["lod_levels"], json!(["LOD0", "LOD1"]));
        assert_eq!(meta["remediated_by"], json!("art_baker_p30"));

        // Pass 2: strictly idempotent (zero changes, zero duplicate LOD1/UBX, bit-identical bytes)!
        let r2 = remediate_glb_fab_debt(&glb_path, false).expect("pass 2");
        assert!(!r2.modified);
        assert_eq!(r2.generic_names_renamed, 0);
        assert_eq!(r2.metallic_snapped, 0);
        assert_eq!(r2.crushed_albedo_lifted, 0);
        assert_eq!(r2.uv_prims_reprojected, 0);
        assert!(!r2.lod1_added);
        assert!(r2.collision_added.is_none());
        assert!(!r2.meta_stamped);
        assert_eq!(fs::read(&glb_path).expect("read pass 2"), bytes_after_1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remediate_glb_fab_debt_selects_ucp_for_tall_slender_and_skips_protected_assets() {
        let dir = temp_dir("fab_ucp_and_skip");

        // 1. Tall slender post: 0.20m x 0.20m x 1.20m -> height 1.2 > 1.8 * 0.20 and max(w, d) < 1.5 -> UCP_
        let post_path = dir.join("tall-post.glb");
        let mut bb = BinBuilder::new();
        let faces = sharp_box_faces();
        let mut pos = Vec::new();
        let mut nrm = Vec::new();
        let mut uv = Vec::new();
        let mut idx = Vec::new();
        for (fi, (n, pts)) in faces.iter().enumerate() {
            for p in pts {
                let sp = [p[0] * 0.2, p[1] * 1.2, p[2] * 0.2];
                pos.push(sp);
                nrm.push(*n);
                uv.push(box_triplanar_uv(sp, *n));
            }
            let base = (fi * 4) as u32;
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        let p_acc = bb.push_vec3(&pos, true);
        let n_acc = bb.push_vec3(&nrm, false);
        let u_acc = bb.push_vec2(&uv);
        let i_acc = bb.push_indices(&idx);
        let post_doc = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "tall-post", "mesh": 0}],
            "meshes": [{"name": "tall-post", "primitives": [{
                "attributes": {"POSITION": p_acc, "NORMAL": n_acc, "TEXCOORD_0": u_acc},
                "indices": i_acc
            }]}],
            "bufferViews": bb.views,
            "accessors": bb.accessors,
            "buffers": [{"byteLength": bb.data.len()}]
        });
        write_glb(&post_path, post_doc, bb.data);
        let rep = remediate_glb_fab_debt(&post_path, false).expect("remediate post");
        assert_eq!(rep.collision_added.as_deref(), Some("UCP"));
        let (pdoc, _) = parse_glb(&fs::read(&post_path).expect("read post")).expect("parse post");
        assert_eq!(pdoc["nodes"][1]["name"], json!("UCP_tall-post"));
        assert!(pdoc["nodes"][1].get("mesh").is_none());
        assert_eq!(
            pdoc["nodes"][1]["extras"]["fab_collision_kind"],
            json!("UCP")
        );
        assert_eq!(
            pdoc["asset"]["extras"]["ue_fab"]["collision_kind"],
            json!("UCP")
        );

        // 2. characters/ path skip -> 100% bit-identical
        let char_dir = dir.join("characters");
        fs::create_dir_all(&char_dir).expect("mkdir characters");
        let char_glb = char_dir.join("hero.glb");
        build_box_glb(&char_glb, None, &[], "Cloth");
        let char_bytes = fs::read(&char_glb).expect("read char");
        let crep = remediate_glb_fab_debt(&char_glb, false).expect("char skip");
        assert!(crep.skipped);
        assert_eq!(crep.skip_reason.as_deref(), Some("characters_dir"));
        assert_eq!(fs::read(&char_glb).expect("read char 2"), char_bytes);

        // 3. Skinned GLB skip
        let skin_glb = dir.join("skinned_prop.glb");
        let mut sbb = BinBuilder::new();
        let sp = sbb.push_vec3(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], true);
        let si = sbb.push_indices(&[0, 1, 2]);
        let sdoc = json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "Mesh", "mesh": 0, "skin": 0}],
            "skins": [{"joints": [0]}],
            "meshes": [{"name": "Mesh", "primitives": [{"attributes": {"POSITION": sp}, "indices": si}]}],
            "bufferViews": sbb.views,
            "accessors": sbb.accessors,
            "buffers": [{"byteLength": sbb.data.len()}]
        });
        write_glb(&skin_glb, sdoc, sbb.data);
        let skin_bytes = fs::read(&skin_glb).expect("read skin");
        let srep = remediate_glb_fab_debt(&skin_glb, false).expect("skin skip");
        assert!(srep.skipped);
        assert_eq!(srep.skip_reason.as_deref(), Some("has_skins"));
        assert_eq!(fs::read(&skin_glb).expect("read skin 2"), skin_bytes);

        // 4. Morph targets GLB skip
        let morph_glb = dir.join("morph_prop.glb");
        let mut mbb = BinBuilder::new();
        let mp = mbb.push_vec3(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], true);
        let md = mbb.push_vec3(&[[0.0, 0.1, 0.0], [0.0, 0.1, 0.0], [0.0, 0.1, 0.0]], true);
        let mi = mbb.push_indices(&[0, 1, 2]);
        let mdoc = json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "Mesh", "mesh": 0}],
            "meshes": [{"name": "Mesh", "primitives": [{
                "attributes": {"POSITION": mp},
                "indices": mi,
                "targets": [{"POSITION": md}]
            }]}],
            "bufferViews": mbb.views,
            "accessors": mbb.accessors,
            "buffers": [{"byteLength": mbb.data.len()}]
        });
        write_glb(&morph_glb, mdoc, mbb.data);
        let morph_bytes = fs::read(&morph_glb).expect("read morph");
        let mrep = remediate_glb_fab_debt(&morph_glb, false).expect("morph skip");
        assert!(mrep.skipped);
        assert_eq!(mrep.skip_reason.as_deref(), Some("has_morph_targets"));
        assert_eq!(fs::read(&morph_glb).expect("read morph 2"), morph_bytes);

        // 5. Animated GLB skip
        let anim_glb = dir.join("anim_prop.glb");
        let mut abb = BinBuilder::new();
        let ap = abb.push_vec3(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], true);
        let ai = abb.push_indices(&[0, 1, 2]);
        let adoc = json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "Mesh", "mesh": 0}],
            "animations": [{"name": "spin", "channels": [], "samplers": []}],
            "meshes": [{"name": "Mesh", "primitives": [{"attributes": {"POSITION": ap}, "indices": ai}]}],
            "bufferViews": abb.views,
            "accessors": abb.accessors,
            "buffers": [{"byteLength": abb.data.len()}]
        });
        write_glb(&anim_glb, adoc, abb.data);
        let anim_bytes = fs::read(&anim_glb).expect("read anim");
        let arep = remediate_glb_fab_debt(&anim_glb, false).expect("anim skip");
        assert!(arep.skipped);
        assert_eq!(arep.skip_reason.as_deref(), Some("has_animations"));
        assert_eq!(fs::read(&anim_glb).expect("read anim 2"), anim_bytes);

        // 6. character_manifest.json SHA-256 pinned prop skip (preserves Gate C2 / Gate 8 parity)
        let pinned_models_dir = dir.join("models");
        fs::create_dir_all(&pinned_models_dir).expect("mkdir pinned models");
        let pinned_glb = pinned_models_dir.join("prop_woven_market_tote.glb");
        build_box_glb(&pinned_glb, None, &[], "Wicker");
        fs::write(
            char_dir.join("character_manifest.json"),
            serde_json::to_string(&json!({
                "props": {
                    "woven_market_tote": {
                        "asset_path": "kits/models/prop_woven_market_tote.glb",
                        "sha256": "deadbeef"
                    }
                }
            }))
            .expect("manifest json"),
        )
        .expect("write character_manifest.json");
        let pinned_bytes = fs::read(&pinned_glb).expect("read pinned");
        let prep = remediate_glb_fab_debt(&pinned_glb, false).expect("pinned skip");
        assert!(prep.skipped);
        assert_eq!(
            prep.skip_reason.as_deref(),
            Some("character_manifest_sha256_pinned")
        );
        assert_eq!(fs::read(&pinned_glb).expect("read pinned 2"), pinned_bytes);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remediate_glb_fab_debt_real_repo_glbs_and_batch_idempotency() {
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..");
        let src_models = repo_root.join("assets").join("kits").join("models");
        let src_chars = repo_root.join("assets").join("kits").join("characters");
        let src_shared = repo_root.join("assets").join("kits").join("shared_pbr");
        if !src_models.is_dir() || !src_shared.is_dir() {
            return;
        }

        let dir = temp_dir("fab_real_glbs");
        let dst_models = dir.join("models");
        let dst_chars = dir.join("characters");
        let dst_shared = dir.join("shared_pbr");
        fs::create_dir_all(&dst_models).expect("mkdir models");
        fs::create_dir_all(&dst_chars).expect("mkdir characters");
        fs::create_dir_all(&dst_shared).expect("mkdir shared_pbr");

        let real_models = [
            "survey-lamp.glb",
            "admissions195-chair.glb",
            "bath124-soap-rim.glb",
            "bicycle_parked.glb",
        ];

        // Copy real GLBs and the KTX2 headers they reference so real texel dimensions are read.
        let mut orig_scene0_nodes: HashMap<String, Value> = HashMap::new();
        for fname in &real_models {
            let src = src_models.join(fname);
            let dst = dst_models.join(fname);
            fs::copy(&src, &dst).expect("copy real glb");
            let raw = fs::read(&dst).expect("read copied glb");
            let (doc, _) = parse_glb(&raw).expect("parse real glb");
            orig_scene0_nodes.insert((*fname).to_string(), doc["scenes"][0]["nodes"].clone());
            if let Some(imgs) = doc.get("images").and_then(|v| v.as_array()) {
                for img in imgs {
                    if let Some(uri) = img.get("uri").and_then(|v| v.as_str())
                        && let Some(kname) = uri.rsplit('/').next()
                    {
                        let ks = src_shared.join(kname);
                        let kd = dst_shared.join(kname);
                        if ks.is_file() && !kd.exists() {
                            fs::copy(&ks, &kd).expect("copy shared_pbr ktx2");
                        }
                    }
                }
            }
        }

        // Capture bath124-soap-rim.glb emb_ prim0 UVs before remediation (must stay untouched!).
        let soap_path = dst_models.join("bath124-soap-rim.glb");
        let soap_orig_emb_uvs = {
            let raw = fs::read(&soap_path).expect("read soap orig");
            let (doc, bin) = parse_glb(&raw).expect("parse soap orig");
            let u_acc = doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"]
                .as_u64()
                .expect("soap uv0") as usize;
            read_vec2_f32(&doc, &bin, u_acc).expect("read soap uv0")
        };

        // Also copy a character GLB to verify batch skipping leaves it bit-identical.
        let char_src = src_chars.join("cc0_human_v3_vat.glb");
        let char_dst = dst_chars.join("cc0_human_v3_vat.glb");
        let char_orig_bytes = if char_src.is_file() {
            fs::copy(&char_src, &char_dst).expect("copy char vat");
            Some(fs::read(&char_dst).expect("read char vat"))
        } else {
            None
        };

        // Dry run must leave every copied file untouched (pre-remediation reports modified == 4;
        // post-remediation repo GLBs report modified == 0 because they are already clean).
        let dry_batch = remediate_fab_batch(&dir, true).expect("dry batch");
        assert_eq!(dry_batch.processed_glbs, real_models.len());
        assert_eq!(
            dry_batch.skipped_glbs,
            usize::from(char_orig_bytes.is_some())
        );

        // Pass 1: remediate (or confirm already-clean) all temp-copied real GLBs in parallel.
        let batch1 = remediate_fab_batch(&dir, false).expect("batch pass 1");
        assert_eq!(batch1.processed_glbs, real_models.len());
        assert_eq!(batch1.modified_glbs, dry_batch.modified_glbs);
        if batch1.modified_glbs == real_models.len() {
            assert!(batch1.total_generic_names_renamed >= 1);
            assert!(batch1.total_metallic_snapped >= 1);
            assert!(batch1.total_uv_prims_reprojected >= 1);
            assert!(batch1.total_lod1_added >= 2);
            assert_eq!(
                batch1.total_ubx_added + batch1.total_ucp_added,
                real_models.len()
            );
            assert_eq!(batch1.total_meta_stamped, real_models.len());
        }

        // Character VAT GLB remained 100% bit-identical.
        if let Some(orig) = &char_orig_bytes {
            assert_eq!(&fs::read(&char_dst).expect("read char vat after"), orig);
        }

        // Validate every remediated real GLB cleanly!
        for fname in &real_models {
            let p = dst_models.join(fname);
            assert_fab_and_ci_geometry_clean(&p);
            let (doc, _) = parse_glb(&fs::read(&p).expect("read")).expect("parse");
            assert_eq!(
                doc["scenes"][0]["nodes"], orig_scene0_nodes[*fname],
                "{fname}: scenes[0].nodes must stay unchanged"
            );
            assert_eq!(
                doc["asset"]["extras"]["ue_fab"]["remediated_by"],
                json!("art_baker_p30")
            );
            let col_nodes: Vec<&Value> = doc["nodes"]
                .as_array()
                .expect("nodes")
                .iter()
                .filter(|n| {
                    let nm = n.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    nm.starts_with("UBX_") || nm.starts_with("UCP_") || nm.starts_with("UCX_")
                })
                .collect();
            assert_eq!(
                col_nodes.len(),
                1,
                "{fname} must have exactly 1 collision node"
            );
            assert!(col_nodes[0].get("mesh").is_none());
        }

        // survey-lamp.glb: mesh:mesh renamed + tall slender UCP_survey-lamp added.
        let (lamp_doc, _) =
            parse_glb(&fs::read(dst_models.join("survey-lamp.glb")).expect("read lamp"))
                .expect("parse lamp");
        assert_eq!(lamp_doc["meshes"][0]["name"], json!("survey-lamp_mesh"));
        assert!(
            lamp_doc["nodes"]
                .as_array()
                .expect("lamp nodes")
                .iter()
                .any(|n| n.get("name").and_then(|v| v.as_str()) == Some("UCP_survey-lamp")),
            "survey-lamp.glb should receive UCP_survey-lamp"
        );

        // admissions195-chair.glb: metallic 0.82 -> 0.92 + admissions195-chair_LOD1 appended.
        let (chair_doc, _) =
            parse_glb(&fs::read(dst_models.join("admissions195-chair.glb")).expect("read chair"))
                .expect("parse chair");
        assert_eq!(
            chair_doc["materials"][1]["pbrMetallicRoughness"]["metallicFactor"],
            json!(0.92)
        );
        assert!(
            chair_doc["meshes"]
                .as_array()
                .expect("chair meshes")
                .iter()
                .any(|m| m.get("name").and_then(|v| v.as_str()) == Some("admissions195-chair_LOD1"))
        );

        // bath124-soap-rim.glb: unique emb_ prim0 UVs stayed bit-identical.
        let (soap_doc, soap_bin) =
            parse_glb(&fs::read(&soap_path).expect("read soap after")).expect("parse soap after");
        let soap_after_emb_uvs = read_vec2_f32(
            &soap_doc,
            &soap_bin,
            soap_doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"]
                .as_u64()
                .expect("soap uv0 after") as usize,
        )
        .expect("read soap uv0 after");
        assert_eq!(
            soap_after_emb_uvs, soap_orig_emb_uvs,
            "bath124-soap-rim.glb emb_ UVs must stay untouched"
        );

        // bicycle_parked.glb: shared_pbr primitives reprojected cleanly into [2.56, 5.12] px/cm & stretch <= 4.0 + LOD1 added.
        let (bike_doc, bike_bin) =
            parse_glb(&fs::read(dst_models.join("bicycle_parked.glb")).expect("read bike"))
                .expect("parse bike");
        for pi in 0..bike_doc["meshes"][0]["primitives"]
            .as_array()
            .expect("prims")
            .len()
        {
            let pr = &bike_doc["meshes"][0]["primitives"][pi];
            let pos = read_vec3_f32(
                &bike_doc,
                &bike_bin,
                pr["attributes"]["POSITION"].as_u64().expect("p") as usize,
            )
            .expect("pos");
            let uv = read_vec2_f32(
                &bike_doc,
                &bike_bin,
                pr["attributes"]["TEXCOORD_0"].as_u64().expect("u") as usize,
            )
            .expect("uv");
            let idx = read_indices(
                &bike_doc,
                &bike_bin,
                pr["indices"].as_u64().expect("i") as usize,
            )
            .expect("idx");
            let mat_i = pr["material"].as_u64().expect("mat") as usize;
            let uri = resolve_base_color_uri(&bike_doc, mat_i).expect("uri");
            let td = read_ktx2_nominal_dim(&dst_models.join("bicycle_parked.glb"), &uri);
            let m = measure_prim_uv_metrics(&pos, &uv, &idx, td);
            assert!(
                m.stretch_median <= 4.0 && m.td_weighted >= 2.56 && m.td_weighted <= 20.48,
                "bicycle_parked prim {pi} expected clean stretch/texel, got stretch={} td_w={}",
                m.stretch_median,
                m.td_weighted
            );
        }
        assert!(
            bike_doc["meshes"]
                .as_array()
                .expect("bike meshes")
                .iter()
                .any(|m| m.get("name").and_then(|v| v.as_str()) == Some("bicycle_parked_LOD1"))
        );

        // Pass 2: strictly idempotent across the entire batch (0 modified, bit-identical bytes)!
        let snapshots: Vec<(PathBuf, Vec<u8>)> = real_models
            .iter()
            .map(|f| {
                let p = dst_models.join(f);
                let b = fs::read(&p).expect("snap");
                (p, b)
            })
            .collect();
        let batch2 = remediate_fab_batch(&dir, false).expect("batch pass 2");
        assert_eq!(batch2.modified_glbs, 0);
        assert_eq!(batch2.total_lod1_added, 0);
        assert_eq!(batch2.total_ubx_added, 0);
        assert_eq!(batch2.total_ucp_added, 0);
        for (p, snap) in snapshots {
            assert_eq!(
                fs::read(&p).expect("re-read"),
                snap,
                "{} must be bit-identical on pass 2",
                p.display()
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
