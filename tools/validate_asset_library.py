"""CI validator for all GLBs under assets/kits/** and referenced KTX2 PBR maps (stdlib only).

Hard permanent CI gates enforced (non-zero exit when violated):
  1. Valid glTF 2.0 binary header & JSON chunk, zero files >= 10 MiB, zero byte-identical
     duplicate GLBs, zero missing external image URIs, zero missing Rust `kits/.../*.glb` refs.
  2. Per-material full PBR (`baseColorTexture` + `normalTexture` + `metallicRoughnessTexture` +
     `occlusionTexture`, `AO == ARM`, `roughnessFactor == 1.0`), zero sRGB KTX2 on linear slots
     (`mr`, `ao`, `nrm`), and zero unused internal materials on non-character GLBs.
  3. Semantic material-family & PBR physics rules: `painted-metal` `M <= 0.05`, explicit dielectric
     materials `M <= 0.05`, glass/glazing/windshield never bound to `porcelain`/`brushed-aluminum`/
     `rubber`, mirrors bound to `mirror-glass` (`M >= 0.90`), active headlamp/CRT/LCD/LED optics
     carry non-zero `emissiveFactor` and never bind `porcelain`/`rubber`/`aged-wood`, and
     `prop_woven_market_tote.glb:mat_market_produce` never binds `porcelain`.
  4. Zero primitives missing `TEXCOORD_0`, zero degenerate zero-area UV0 triangles
     (`area3d > 1e-10` and `uv_area < 1e-10`), and tileable `shared_pbr` UV density <= 40 uv/m.
  5. Zero unsupported `COLOR_1`/`COLOR_2` (`COLOR_n`, n >= 1) vertex attributes, zero normal-mapped
     primitives missing `TANGENT`, zero non-unit/non-finite `TANGENT` vertices, and zero non-skinned
     flipped-normal primitives (`dot(face_n, avg_vert_n) < -0.1`).
  6. `COLOR_0` double-AO darkening guard: monochrome greyscale `COLOR_0` (`chroma <= 0.025`,
     excluding VAT palette / OGC cloth meshes) must satisfy `min_grey >= 0.55`.
  7. Full manifest & grounding parity: `fixture_catalog.json` (`families` + `surface_sockets` +
     `prop_bases`), `coastal.json` & `survey.json` model AABB parity (<= 5 mm), and floor-origin
     guard (`|min_y| <= 5 mm`) on non-catalog floor assets.
  8. Orphan hygiene & v3 character/VAT parity: zero `.gitkeep` placeholders, zero stray raw
     `.png`/`.jpg` outside the 12 Rust-hardcoded `kits/models/` textures, zero orphaned `.ktx2`
     or known dead `.glb` files (dynamic-loader aware), v3 character sculpt (`lod0/1/2` +
     `modular_wardrobe_v3_sculpt.glb`) parity, and `vat_manifest.json` <-> `vat_{pos,nrm}.ktx2`
     (`levels == 1`) parity.
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import math
import os
import pathlib
import re
import statistics
import struct
import sys

MAX_FILE_BYTES = 10 * 1024 * 1024
OUTLIER_TRIS = 10_000
MANIFEST_AABB_TOL_M = 0.005
FLOOR_ORIGIN_TOL_M = 0.005
MAX_TILEABLE_UV_DENSITY = 40.0
MIN_AO_GREY = 0.55

RUST_GLB_LITERAL_RE = re.compile(r'"(?:assets/)?(kits/[A-Za-z0-9_./-]+\.glb)(?:#[^"]*)?"')
ALLOWED_TEST_MOCK_REFS: dict[str, set[str]] = {
    "kits/models/replacement.glb": {"crates/bevy_client/src/scene_kit.rs"},
}

# Verified Rust-hardcoded raw PNG/JPG textures under assets/kits/models/ (cannot be deleted without Rust edits)
RUST_HARDCODED_RAW_TEXTURES = frozenset({
    "kits/models/field-linen.png",
    "kits/models/field-frond-print.png",
    "kits/models/freight-yard-print.png",
    "kits/models/orchard-crate-label.png",
    "kits/models/orchard-print.png",
    "kits/models/riverside-print.png",
    "kits/models/spillway-print.png",
    "kits/models/stoneware-print.png",
    "kits/models/workroom-orchard.png",
    "kits/models/workroom-tidal-reach.png",
    "kits/models/observatory-reel.jpg",
    "kits/models/wetland-reel.jpg",
})

# Dead GLBs permanently retired in Wave 3 & Wave 5B (must never return)
RETIRED_DEAD_GLBS = frozenset({
    "kits/models/transit172-shuttle.glb",
    "kits/models/airport175-commuter-aircraft.glb",
    "kits/models/airport175-regional-e175.glb",
    "kits/models/transit173-tile-liner.glb",
    "kits/characters/cc0_human_v2_lod0.glb",
    "kits/characters/cc0_human_v2_lod1.glb",
    "kits/characters/modular_wardrobe_v2.glb",
    "kits/characters/humanoid_lod1.glb",
    "kits/models/char_claire_parisian.glb",
    "kits/models/char_elena_alpine.glb",
    "kits/models/char_julien_parisian.glb",
    "kits/models/char_marcus_engineer.glb",
    "kits/models/hero_vivid_27j_10facs.glb",
    "kits/models/explorer-skinned.glb",
    "kits/models/explorer-skinned-v141.glb",
})

# Intentional elevated/hanging panels, overlays mounted at parent origin, and hinged/lift door leaves
INTENTIONAL_ELEVATED_FLOOR_GAP_MODELS = frozenset({
    "kits/models/bank-divider-panel.glb",
    "kits/models/focal-phosphor.glb",
    "kits/models/home-activity-screen.glb",
    "kits/models/works121-mesh-panel.glb",
    "kits/models/hospital131-lift-left-leaf.glb",
    "kits/models/hospital131-lift-right-leaf.glb",
    "kits/models/partition133-leaf.glb",
})

PRESERVE_COLOR0_FILES = frozenset({
    "cc0_human_v3_vat.glb",
    "modular_wardrobe_v3_sculpt.glb",
    "modular_wardrobe_v3_lod1.glb",
})

# Dynamic Rust loader patterns for KTX2 orphan hygiene
DYNAMIC_TREE_SPECIES = frozenset({"oak", "birch"})
KNOWN_ORPHAN_VEG_FILES = frozenset({
    "kits/vegetation/prairie-understory-nor_gl.ktx2",
    "kits/vegetation/woodland-bough-nor_gl.ktx2",
    "kits/vegetation/woodland-bough-arm.ktx2",
})

# Semantic material gate patterns (run on underscore/hyphen-normalized lowercase names)
_RE_DIELECTRIC_MAT = re.compile(
    r"\b(?:glass|glazing|windscreen|windshield|stoneware|earthenware|ironstone|porcelain|ceramic|"
    r"clay|terracotta|brick|concrete|plaster|wood|wooden|oak|walnut|maple|pine|birch|beech|timber|"
    r"plank|slat|crate|bark|fabric|cloth|linen|cotton|wool|felt|carpet|cushion|mattress|upholster\w*|"
    r"leather|vinyl|rubber|tyre|tire|gasket|paper|card|print|label|poster|leaf|leaves|foliage|"
    r"needle|moss|grass|cactus|ficus|juniper|soil|loam|akadama|mud|produce|polymer|plastic|pvc|"
    r"acrylic|shroud|grille|dashboard|chassis\s+dark|lipping|enamel|powdercoat|powder\s+coat|"
    r"lacquer)\b",
    re.I,
)
_RE_CONDUCTOR_HINT = re.compile(
    r"\b(?:brass|bronze|copper|steel|chrome|chromium|aluminum|aluminium|stainless|nickel|zinc|"
    r"galvaniz\w*|alloy|metal|foil|tin|silver|gold|mirror|silvered|rivet|rivets|bolt|bolts|hinge|"
    r"fittings|cast\s+frame|cast\s+iron|wrought\s+iron|forged\s+iron|wheel\s+rim|wheel\s+hub|"
    r"sedan\s+paint|hatch\s+|suv\s+|pickup\s+|venture\s+silver|j4500\s+silver|cta\s+stainless)\b",
    re.I,
)
_RE_TRUE_GLASS = re.compile(
    r"\b(?:clear\s+jar\s+glass|amber\s+crystal\s+glass|dark\s+bottle\s+glass|tinted\s+glass|"
    r"dark\s+glass|windscreen|windshield|safety\s+glass|plate\s+glass|shower\s+glass|sight\s+glass|"
    r"meter\s+glass|inspection\s+glass|laminated\s+glazing|privacy\s+glazing|headhouse\s+glazing|"
    r"skylight)\b",
    re.I,
)
_RE_TRUE_MIRROR = re.compile(r"\b(?:mirror|silvered)\b", re.I)
_RE_ACTIVE_EMISSIVE_OPTIC = re.compile(
    r"\b(?:clear\s+headlamp\s+lens|fluted\s+clear\s+headlamp|cream\s+sealed\s+headlamps|"
    r"smoked\s+led\s+glass|cold\s+crt\s+phosphor|backlit\s+lcd\s+lens|sleeping\s+crt\s+glass)\b",
    re.I,
)

# UE Fab 9-dimension taxonomy helpers & constants
FAB_TEXEL_BANDS: dict[str, tuple[str, list[float]]] = {
    "character": ("hero_first_person", [5.12, 10.24]),
    "architecture": ("architecture_tiling", [1.28, 5.12]),
    "surface_material": ("architecture_tiling", [1.28, 5.12]),
    "foliage": ("standard_third_person", [2.56, 5.12]),
    "prop": ("standard_third_person", [2.56, 5.12]),
    "model_3d": ("standard_third_person", [2.56, 5.12]),
}
_RE_GENERIC_DCC_NAME = re.compile(
    r"^(?:(?:box|sphere|cylinder|plane|cube|cone|torus|mesh|object|node|polysurface|"
    r"pcube|pcylinder|psphere|circle|icosphere|grid|empty|armature)\d*|"
    r"defaultmaterial\d*|material(?:\.\d+)?|lambert\d+|blinn\d+|phong\d+|"
    r"standardmaterial\d*|unnamed.*)$",
    re.I,
)
_RE_FOLIAGE_ASSET = re.compile(
    r"(?:tree|plant|bush|shrub|flower|hedge|foliage|clover|fern|moss|grass|crop|wheat|"
    r"corn|vine|linden|oak|birch|conifer|cactus|ficus|juniper|clump|leaf|leaves|turf|woodland)",
    re.I,
)
_RE_ARCH_ASSET = re.compile(
    r"(?:wall|facade|door|window|stair|floor|roof|canopy|curb|paving|sett|plaza|dock|bridge|"
    r"pillar|column|arch|partition|divider|panel|balustrade|fence|railing|gate|awning|shell|"
    r"corrugated|masonry|slab|porch|deck|lift|elevator|track|tunnel|headhouse|kiosk|booth|"
    r"stall|shed|barn|bay|frontage|parquet|terrazzo|limestone|concrete|stone)",
    re.I,
)
_RE_OPENPBR_POROSITY = re.compile(r'"([a-z0-9-]+)"\s*=>\s*\(([0-9.]+),\s*([0-9.]+)\)')


def _ensure_art_baker_env() -> None:
    """Route ART_BAKER_BIN to an existing E:\\Dev/CARGO_TARGET_DIR binary so ktx2_io never builds into C:\\target."""
    existing = os.environ.get("ART_BAKER_BIN")
    if existing and pathlib.Path(existing).is_file():
        return
    exe = "art_baker.exe" if os.name == "nt" else "art_baker"
    roots: list[pathlib.Path] = []
    for env_key in ("CARGO_TARGET_DIR", "SL_TARGET_DIR"):
        val = os.environ.get(env_key)
        if val:
            roots.append(pathlib.Path(val))
    if os.name == "nt":
        roots.extend([
            pathlib.Path(r"E:\Dev\w16_target_fab"),
            pathlib.Path(r"E:\Dev\w15_target_fab"),
            pathlib.Path(r"E:\Dev\sl_target"),
        ])
    for root in roots:
        for profile in ("release", "debug"):
            cand = root / profile / exe
            if cand.is_file():
                os.environ["ART_BAKER_BIN"] = str(cand)
                return


def read_ktx2_dims_cached(
    path: pathlib.Path,
    cache: dict[pathlib.Path, tuple[int, int, int, int]],
) -> tuple[int, int, int, int]:
    """Return (width, height, vk_format, level_count) from KTX2 header (cached)."""
    if path in cache:
        return cache[path]
    info = (0, 0, 0, 0)
    if path.is_file() and path.suffix.lower() == ".ktx2":
        with path.open("rb") as fh:
            hdr = fh.read(80)
        if len(hdr) >= 44 and hdr[:12] == b"\xABKTX 20\xBB\r\n\x1A\n":
            vk, _, w, h, _, _, _, levels = struct.unpack_from("<8I", hdr, 12)
            info = (int(w), int(h), int(vk), int(levels))
    cache[path] = info
    return info


def fab_tier_from_px(max_dim_px: int) -> str:
    if max_dim_px >= 8192:
        return "Raw"
    if max_dim_px >= 4096:
        return "High"
    if max_dim_px >= 2048:
        return "Medium"
    if max_dim_px > 0:
        return "Low"
    return "None"


def classify_fab_asset_type(rel_glb: str, doc: dict, is_catalog_model: bool) -> str:
    if rel_glb.startswith("kits/characters/") or bool(doc.get("skins")):
        return "character"
    if rel_glb.startswith("kits/vegetation/") or _RE_FOLIAGE_ASSET.search(rel_glb):
        return "foliage"
    if rel_glb.startswith(("kits/surfaces/", "kits/decals/")):
        return "surface_material"
    if is_catalog_model:
        return "prop"
    if _RE_ARCH_ASSET.search(rel_glb):
        return "architecture"
    if rel_glb.startswith("kits/models/"):
        return "prop"
    return "model_3d"


def accessor_bounds_fallback(doc: dict) -> tuple[list[float], list[float]] | None:
    """Compute [min_xyz, max_xyz] from POSITION accessor min/max for skinned GLBs."""
    accs = doc.get("accessors", [])
    mn = [math.inf, math.inf, math.inf]
    mx = [-math.inf, -math.inf, -math.inf]
    found = False
    for m in doc.get("meshes", []):
        for pr in m.get("primitives", []):
            pidx = pr.get("attributes", {}).get("POSITION")
            if pidx is None:
                continue
            acc = accs[pidx]
            amin, amax = acc.get("min"), acc.get("max")
            if amin and amax and len(amin) == 3 and len(amax) == 3:
                for i in range(3):
                    mn[i] = min(mn[i], float(amin[i]))
                    mx[i] = max(mx[i], float(amax[i]))
                found = True
    return (mn, mx) if found else None


def parse_openpbr_wet_sheen_families(repo: pathlib.Path) -> set[str]:
    """Read-only scan of material_ontology.rs for families with OpenPBR porosity_01 > 0 or fuzz_sheen_01 > 0."""
    ontology_rs = repo / "crates" / "art_baker" / "src" / "material_ontology.rs"
    if not ontology_rs.is_file():
        return set()
    src = ontology_rs.read_text(encoding="utf-8")
    active: set[str] = set()
    for m in _RE_OPENPBR_POROSITY.finditer(src):
        fam, por, fuzz = m.group(1), float(m.group(2)), float(m.group(3))
        if por > 0.0 or fuzz > 0.0:
            active.add(fam)
    return active

COMP_FMT = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
COMP_SIZE = {5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4}
TYPE_NCOMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}
IDENTITY = (
    (1.0, 0.0, 0.0, 0.0),
    (0.0, 1.0, 0.0, 0.0),
    (0.0, 0.0, 1.0, 0.0),
    (0.0, 0.0, 0.0, 1.0),
)


def parse_glb(path: pathlib.Path) -> tuple[dict, memoryview]:
    raw = path.read_bytes()
    if len(raw) < 20 or raw[:4] != b"glTF":
        raise ValueError("invalid glTF magic")
    version, total_len = struct.unpack_from("<II", raw, 4)
    if version != 2 or total_len > len(raw):
        raise ValueError(f"unsupported version={version} len={total_len}/{len(raw)}")
    jlen, jtype = struct.unpack_from("<II", raw, 12)
    if jtype != 0x4E4F534A:
        raise ValueError("first GLB chunk is not JSON")
    doc = json.loads(raw[20 : 20 + jlen].decode("utf-8"))
    bstart = 20 + jlen
    if bstart + 8 <= len(raw):
        blen, btype = struct.unpack_from("<I4s", raw, bstart)
        if btype != b"BIN\0":
            raise ValueError("second GLB chunk is not BIN")
        bin_mv = memoryview(raw)[bstart + 8 : bstart + 8 + blen]
    else:
        bin_mv = memoryview(b"")
    return doc, bin_mv


def read_accessor_tuples(doc: dict, bin_mv: memoryview, acc_idx: int) -> list[tuple]:
    acc = doc["accessors"][acc_idx]
    bv = doc["bufferViews"][acc["bufferView"]]
    ct = acc["componentType"]
    ncomp = TYPE_NCOMP[acc["type"]]
    count = int(acc["count"])
    off = int(bv.get("byteOffset", 0)) + int(acc.get("byteOffset", 0))
    item_sz = COMP_SIZE[ct] * ncomp
    stride = int(bv.get("byteStride", item_sz))
    st = struct.Struct("<" + COMP_FMT[ct] * ncomp)
    if stride == item_sz:
        return list(st.iter_unpack(bin_mv[off : off + count * item_sz]))
    return [st.unpack_from(bin_mv, off + i * stride) for i in range(count)]


def mesh_tris(gltf: dict, mesh_idx: int) -> int:
    accs = gltf.get("accessors", [])
    total = 0
    for prim in gltf.get("meshes", [])[mesh_idx].get("primitives", []):
        mode = prim.get("mode", 4)
        if mode != 4:
            continue
        if "indices" in prim:
            total += accs[prim["indices"]]["count"] // 3
        elif "POSITION" in prim.get("attributes", {}):
            total += accs[prim["attributes"]["POSITION"]]["count"] // 3
    return total


def tex_uri(gltf: dict, info: dict | None) -> str | None:
    if not info:
        return None
    tex = gltf.get("textures", [])[info["index"]]
    src = tex.get("extensions", {}).get("KHR_texture_basisu", {}).get("source", tex.get("source"))
    if src is None:
        return None
    return gltf.get("images", [])[src].get("uri")


def _node_matrix(node: dict) -> tuple:
    if "matrix" in node:
        a = node["matrix"]
        return tuple(tuple(float(a[col * 4 + row]) for col in range(4)) for row in range(4))
    tx, ty, tz = node.get("translation", [0.0, 0.0, 0.0])
    sx, sy, sz = node.get("scale", [1.0, 1.0, 1.0])
    qx, qy, qz, qw = node.get("rotation", [0.0, 0.0, 0.0, 1.0])
    ql = math.sqrt(qx * qx + qy * qy + qz * qz + qw * qw) or 1.0
    x, y, z, w = qx / ql, qy / ql, qz / ql, qw / ql
    r00, r01, r02 = 1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)
    r10, r11, r12 = 2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)
    r20, r21, r22 = 2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)
    return (
        (r00 * sx, r01 * sy, r02 * sz, float(tx)),
        (r10 * sx, r11 * sy, r12 * sz, float(ty)),
        (r20 * sx, r21 * sy, r22 * sz, float(tz)),
        (0.0, 0.0, 0.0, 1.0),
    )


def _mul4(a: tuple, b: tuple) -> tuple:
    return tuple(
        tuple(sum(a[r][k] * b[k][c] for k in range(4)) for c in range(4))
        for r in range(4)
    )


def scene0_bounds(doc: dict, bin_mv: memoryview) -> tuple[list[float], list[float], float] | None:
    """Return (min_xyz, max_xyz, max_radius_xz) for static scene-0 GLBs."""
    if doc.get("skins") or doc.get("animations"):
        return None
    scenes = doc.get("scenes", [])
    nodes = doc.get("nodes", [])
    meshes = doc.get("meshes", [])
    if not scenes:
        return None
    pending = [(ni, IDENTITY) for ni in scenes[0].get("nodes", [])]
    seen: set[int] = set()
    mn = [math.inf, math.inf, math.inf]
    mx = [-math.inf, -math.inf, -math.inf]
    rad_xz = 0.0
    any_v = False
    while pending:
        ni, parent = pending.pop()
        if ni in seen:
            continue
        seen.add(ni)
        node = nodes[ni]
        mat = _mul4(parent, _node_matrix(node))
        for ch in node.get("children", []):
            pending.append((ch, mat))
        if "mesh" not in node:
            continue
        r0, r1, r2 = mat[0], mat[1], mat[2]
        for prim in meshes[node["mesh"]].get("primitives", []):
            if "POSITION" not in prim.get("attributes", {}):
                continue
            pts = read_accessor_tuples(doc, bin_mv, prim["attributes"]["POSITION"])
            for px, py, pz in pts:
                wx = r0[0] * px + r0[1] * py + r0[2] * pz + r0[3]
                wy = r1[0] * px + r1[1] * py + r1[2] * pz + r1[3]
                wz = r2[0] * px + r2[1] * py + r2[2] * pz + r2[3]
                if wx < mn[0]: mn[0] = wx
                if wy < mn[1]: mn[1] = wy
                if wz < mn[2]: mn[2] = wz
                if wx > mx[0]: mx[0] = wx
                if wy > mx[1]: mx[1] = wy
                if wz > mx[2]: mx[2] = wz
                r = math.hypot(wx, wz)
                if r > rad_xz:
                    rad_xz = r
                any_v = True
    return (mn, mx, rad_xz) if any_v else None


def load_live_rust_code(repo: pathlib.Path) -> tuple[str, dict[str, list[str]]]:
    crates_dir = repo / "crates"
    if not crates_dir.is_dir():
        return "", {}
    code_lines: list[str] = []
    glb_refs: dict[str, list[str]] = collections.defaultdict(list)
    for rs_path in sorted(crates_dir.rglob("*.rs")):
        rel_rs = rs_path.relative_to(repo).as_posix()
        text = rs_path.read_text(encoding="utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            for match in RUST_GLB_LITERAL_RE.finditer(line):
                glb_refs[match.group(1)].append(f"{rel_rs}:{lineno}")
            if not line.lstrip().startswith("//"):
                code_lines.append(line)
    return "\n".join(code_lines), glb_refs


def cross_check_rust_glb_refs(repo: pathlib.Path, glb_refs: dict[str, list[str]]) -> tuple[int, list[str]]:
    assets_dir = repo / "assets"
    missing: list[str] = []
    for asset_rel, locs in sorted(glb_refs.items()):
        allowed_files = ALLOWED_TEST_MOCK_REFS.get(asset_rel)
        if allowed_files is not None and all(loc.split(":", 1)[0] in allowed_files for loc in locs):
            continue
        if not (assets_dir / asset_rel).is_file():
            missing.append(f"{asset_rel} ({', '.join(locs[:3])})")
    return len(glb_refs), missing


def check_orphan_ktx2_and_strays(
    repo: pathlib.Path,
    assets_dir: pathlib.Path,
    kits_dir: pathlib.Path,
    glb_referenced_ktx2: set[str],
    live_rs_code: str,
) -> tuple[list[str], list[str], list[str]]:
    manifest_text = "\n".join(
        p.read_text(encoding="utf-8", errors="replace")
        for p in sorted(kits_dir.rglob("*.json"))
    )
    orphan_ktx2: list[str] = []
    for kp in sorted(kits_dir.rglob("*.ktx2")):
        rel = kp.relative_to(assets_dir).as_posix()
        if rel in glb_referenced_ktx2:
            continue
        if rel in KNOWN_ORPHAN_VEG_FILES:
            orphan_ktx2.append(rel)
            continue
        if rel in live_rs_code or kp.name in live_rs_code or kp.name in manifest_text:
            continue
        stem = kp.name
        for suf in (
            "-Diffuse.ktx2",
            "-nor_gl.ktx2",
            "-normal.ktx2",
            "-arm.ktx2",
            "-depth.ktx2",
            "-bark.ktx2",
            "-spray.ktx2",
            ".ktx2",
        ):
            if stem.endswith(suf):
                stem = stem[: -len(suf)]
                break
        if rel.startswith("kits/vegetation/") and any(stem == f"{sp}-spray" for sp in DYNAMIC_TREE_SPECIES):
            continue
        if (
            f'"{stem}"' in live_rs_code
            or f'"{stem}-' in live_rs_code
            or f"/{stem}-" in live_rs_code
            or f"/{stem}." in live_rs_code
        ):
            continue
        orphan_ktx2.append(rel)

    gitkeeps = [p.relative_to(assets_dir).as_posix() for p in sorted(kits_dir.rglob(".gitkeep"))]
    stray_raw_images: list[str] = []
    for ext in ("*.png", "*.jpg", "*.jpeg"):
        for img in sorted(kits_dir.rglob(ext)):
            rel = img.relative_to(assets_dir).as_posix()
            if rel not in RUST_HARDCODED_RAW_TEXTURES:
                stray_raw_images.append(rel)

    return orphan_ktx2, gitkeeps, stray_raw_images


def check_v3_character_and_vat_parity(assets_dir: pathlib.Path) -> list[str]:
    char_dir = assets_dir / "kits" / "characters"
    errors: list[str] = []
    if not char_dir.is_dir():
        return errors

    expected_v3 = {
        "cc0_human_v3_sculpt_lod0.glb": (72, 42, 30000),
        "cc0_human_v3_sculpt_lod1.glb": (38, 6, 12000),
        "cc0_human_v3_sculpt_lod2.glb": (38, 0, 4000),
        "modular_wardrobe_v3_sculpt.glb": (72, 0, 95000),
        "modular_wardrobe_v3_lod1.glb": (38, 0, 36000),
        "cc0_human_v3_vat.glb": (19, 0, 900),
    }
    for fname, (exp_j, exp_m, max_t) in expected_v3.items():
        p = char_dir / fname
        if not p.is_file():
            errors.append(f"missing required v3 character asset: kits/characters/{fname}")
            continue
        doc, _ = parse_glb(p)
        skins = doc.get("skins", [])
        if not skins or len(skins[0].get("joints", [])) != exp_j:
            got = len(skins[0].get("joints", [])) if skins else 0
            errors.append(f"{fname}: joints={got}, expected {exp_j}")
        max_morph = max(
            (len(pr.get("targets", [])) for m in doc.get("meshes", []) for pr in m.get("primitives", [])),
            default=0,
        )
        if max_morph != exp_m:
            errors.append(f"{fname}: morph_targets={max_morph}, expected {exp_m}")
        if max_t is not None:
            tris = sum(mesh_tris(doc, mi) for mi in range(len(doc.get("meshes", []))))
            if tris > max_t:
                errors.append(f"{fname}: triangles={tris} > {max_t}")
        if fname in ("modular_wardrobe_v3_sculpt.glb", "modular_wardrobe_v3_lod1.glb"):
            mnames = [m.get("name", "") for m in doc.get("meshes", [])]
            ng = sum(1 for n in mnames if n.startswith("garment_"))
            nh = sum(1 for n in mnames if n.startswith("hair_"))
            ns = sum(1 for n in mnames if n.startswith("shoe_"))
            if ng < 36 or nh < 48 or ns < 16:
                errors.append(f"{fname}: garment/hair/shoe counts {ng}/{nh}/{ns} < 36/48/16")

    vm_path = char_dir / "vat_manifest.json"
    if vm_path.is_file():
        vm = json.loads(vm_path.read_text(encoding="utf-8"))
        if vm.get("mesh_file") != "cc0_human_v3_vat.glb":
            errors.append(f"vat_manifest.json mesh_file={vm.get('mesh_file')!r}, expected 'cc0_human_v3_vat.glb'")
        if len(vm.get("joint_names", [])) != 19 or "R_Foot" not in vm.get("joint_names", []):
            errors.append(f"vat_manifest.json expected 19 joints including R_Foot")
        for key, fmt_key in (("vat_pos_file", "vat_pos_vk_format"), ("vat_nrm_file", "vat_nrm_vk_format")):
            vp = char_dir / vm[key]
            if not vp.is_file():
                errors.append(f"missing VAT file: {vp.name}")
                continue
            raw = vp.read_bytes()
            if len(raw) < 80 or raw[:12] != b"\xABKTX 20\xBB\r\n\x1A\n":
                errors.append(f"{vp.name}: invalid KTX2 header")
                continue
            vk, _, w, h, _, _, _, lv = struct.unpack_from("<8I", raw, 12)
            if (w, h) != (vm["vertex_count"], vm["total_frames"]):
                errors.append(f"{vp.name}: dims {w}x{h} != {vm['vertex_count']}x{vm['total_frames']}")
            if vk != vm[fmt_key]:
                errors.append(f"{vp.name}: vkFormat {vk} != {vm[fmt_key]}")
            if lv != 1:
                errors.append(f"{vp.name}: levelCount={lv}, expected 1")

    # Enforce Gates C1, C2, C3 (global character VRAM <= 58 MiB, manifest SHA-256/slot parity,
    # IBM parity < 1e-4, normalized weights, zero lower-leg skirt weights, COLOR_0 pins, hair alpha 10%-40%)
    _ensure_art_baker_env()
    art_dir = pathlib.Path(__file__).resolve().parent / "art_pipeline"
    if art_dir.is_dir():
        if str(art_dir) not in sys.path:
            sys.path.insert(0, str(art_dir))
        try:
            from check_fixture_catalog import check_char_vram

            vram_res = check_char_vram(assets_dir)
            errors.extend(vram_res.get("errors", []))
        except Exception as exc:
            errors.append(f"Gate C1-C3 check_char_vram import/exec failed: {exc}")
    return errors


REQUIRED_DEDICATED_SEMANTIC_FAMILIES: dict[str, bool] = {
    "clear-glass": False,
    "mirror-glass": True,
    "emissive-optic": False,
    "ceramic-glaze": False,
    "painted-metal": False,
    "bare-steel": True,
    "brushed-aluminum": True,
    "copper": True,
    "brass": True,
    "oak-timber": False,
    "aged-wood": False,
    "foliage-matte": False,
    "soil-loam": False,
    "matte-polymer": False,
}

_ONTOLOGY_SPEC_RE = re.compile(
    r'spec\(\s*"([^"]+)"\s*,\s*(true|false)\s*,\s*([0-9.]+)\s*,\s*'
    r"\[\s*([0-9.]+)\s*,\s*([0-9.]+)\s*\]\s*,\s*([0-9.]+)\s*,\s*"
    r"AcousticClass::([A-Za-z]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*"
    r"([0-9.]+)\s*,\s*FootfallTimbre::([A-Za-z]+)\s*,?\s*\)",
    re.S,
)


def check_material_ontology_parity(
    repo: pathlib.Path,
    assets_dir: pathlib.Path,
    glb_referenced_ktx2: set[str],
) -> tuple[int, list[str]]:
    """Read-only parity audit between crates/art_baker/src/material_ontology.rs and assets/kits/shared_pbr."""
    ontology_rs = repo / "crates" / "art_baker" / "src" / "material_ontology.rs"
    shared_dir = assets_dir / "kits" / "shared_pbr"
    errors: list[str] = []
    if not ontology_rs.is_file():
        return 0, [f"missing unified material ontology source: {ontology_rs}"]
    if not shared_dir.is_dir():
        return 0, [f"missing shared_pbr directory: {shared_dir}"]

    src = ontology_rs.read_text(encoding="utf-8")
    specs: dict[str, dict] = {}
    valid_acoustics = {"stone", "wood", "velvet", "glass"}
    valid_footfalls = {"paved", "wood", "metal", "ceramic", "carpet", "earth", "gravel"}

    for m in _ONTOLOGY_SPEC_RE.finditer(src):
        fam = m.group(1)
        is_cond = m.group(2) == "true"
        mf = float(m.group(3))
        r_lo, r_hi = float(m.group(4)), float(m.group(5))
        f0_ior = float(m.group(6))
        ac_cls = m.group(7).lower()
        sab_mid = float(m.group(8))
        sab_hi = float(m.group(9))
        tl_db = float(m.group(10))
        footfall = m.group(11).lower()

        if fam in specs:
            errors.append(f"duplicate ontology family_id `{fam}`")
        specs[fam] = {
            "is_conductor": is_cond,
            "metallic_factor": mf,
            "roughness_range": (r_lo, r_hi),
            "f0_ior": f0_ior,
            "acoustic_class": ac_cls,
            "sabine_absorption_mid": sab_mid,
            "sabine_absorption_hi": sab_hi,
            "transmission_loss_db": tl_db,
            "footfall_timbre": footfall,
        }

        if not is_cond:
            if mf != 0.0:
                errors.append(f"ontology `{fam}` dielectric metallic_factor={mf} != 0.0")
            if not (1.30 <= f0_ior <= 2.42):
                errors.append(f"ontology `{fam}` dielectric f0_ior={f0_ior} outside [1.30, 2.42]")
        else:
            if not (0.90 <= mf <= 1.0):
                errors.append(f"ontology `{fam}` conductor metallic_factor={mf} outside [0.90, 1.0]")
            if f0_ior < 5.0:
                errors.append(f"ontology `{fam}` conductor f0_ior={f0_ior} < 5.0")
        if not (0.01 <= r_lo < r_hi <= 1.0):
            errors.append(f"ontology `{fam}` invalid roughness_range=[{r_lo}, {r_hi}]")
        if ac_cls not in valid_acoustics:
            errors.append(f"ontology `{fam}` invalid acoustic_class={ac_cls}")
        if footfall not in valid_footfalls:
            errors.append(f"ontology `{fam}` invalid footfall_timbre={footfall}")
        if not (0.005 <= sab_mid <= 0.98 and 0.005 <= sab_hi <= 0.98):
            errors.append(f"ontology `{fam}` invalid sabine absorption ({sab_mid}, {sab_hi})")
        if not (1.0 <= tl_db <= 60.0):
            errors.append(f"ontology `{fam}` invalid transmission_loss_db={tl_db}")

    disk_families = {
        re.sub(r"-(?:Diffuse|nor_gl|normal|arm|depth|bark|spray)\.ktx2$", "", p.name)
        for p in shared_dir.glob("*.ktx2")
        if not p.name.startswith(("char_", "emb_"))
    }
    missing_from_ontology = sorted(disk_families - specs.keys())
    if missing_from_ontology:
        errors.append(f"shared_pbr families missing from material_ontology.rs: {missing_from_ontology}")
    missing_on_disk = sorted(specs.keys() - disk_families)
    if missing_on_disk:
        errors.append(f"ontology families missing from assets/kits/shared_pbr: {missing_on_disk}")

    for req_fam, exp_cond in sorted(REQUIRED_DEDICATED_SEMANTIC_FAMILIES.items()):
        entry = specs.get(req_fam)
        if entry is None:
            errors.append(f"missing required dedicated semantic family `{req_fam}`")
        elif entry["is_conductor"] != exp_cond:
            errors.append(
                f"dedicated family `{req_fam}` is_conductor={entry['is_conductor']} != {exp_cond}"
            )

    for rel_ktx in sorted(glb_referenced_ktx2):
        if not rel_ktx.startswith("kits/shared_pbr/"):
            continue
        fname = pathlib.Path(rel_ktx).name
        if fname.startswith(("char_", "emb_")):
            continue
        stem = re.sub(r"-(?:Diffuse|nor_gl|normal|arm|depth|bark|spray)\.ktx2$", "", fname)
        if stem not in specs:
            errors.append(f"GLB-referenced shared_pbr family `{stem}` ({rel_ktx}) missing from ontology")

    return len(specs), errors


def main() -> int:
    ap = argparse.ArgumentParser(description="Validate recursive GLB & KTX2 asset library against 8 hard CI gates.")
    ap.add_argument("--repo", type=pathlib.Path, default=pathlib.Path("."))
    ap.add_argument("--out", type=pathlib.Path, default=None, help="Optional JSON report path")
    ap.add_argument("--strict-missing-normal", action="store_true", default=True)
    ap.add_argument(
        "--max-flat-materials",
        type=int,
        default=0,
        help="Maximum allowed flat untextured materials across assets/kits/** (default: 0)",
    )
    ap.add_argument(
        "--skip-rust-check",
        action="store_true",
        default=False,
        help="Skip cross-checking crates/**/*.rs string-literal refs & orphan KTX2s",
    )
    ap.add_argument(
        "--fab-audit",
        nargs="?",
        const=pathlib.Path("local/evidence/qa/fab_asset_scorecard.json"),
        default=None,
        type=pathlib.Path,
        help="Score every GLB under assets/kits/** across all 9 official UE Fab dimensions and write JSON scorecard.",
    )
    args = ap.parse_args()

    repo = args.repo.resolve()
    assets_dir = repo / "assets"
    kits_dir = assets_dir / "kits"
    glbs = sorted(kits_dir.rglob("*.glb")) if kits_dir.is_dir() else []
    if not glbs:
        print(f"ERROR: no GLBs found under {kits_dir}", file=sys.stderr)
        return 2

    errors: list[str] = []
    base_uris: set[pathlib.Path] = set()
    lin_uris: dict[pathlib.Path, set[str]] = {}
    glb_referenced_ktx2: set[str] = set()

    missing_uris: list[str] = []
    missing_tangents: list[str] = []
    bad_tangents: list[str] = []
    missing_normals: list[str] = []
    incomplete_pbr_mats: list[str] = []
    ao_ne_arm_mats: list[str] = []
    double_rough_mats: list[str] = []
    unused_mat_glbs: list[str] = []
    semantic_errors: list[str] = []
    missing_uv0: list[str] = []
    degen_uv0: list[str] = []
    uv_density_outliers: list[str] = []
    flipped_normal_prims: list[str] = []
    unsupported_color_attrs: list[str] = []
    double_ao_prims: list[str] = []
    floating_floor_assets: list[str] = []
    manifest_aabb_errors: list[str] = []
    retired_dead_glbs_found: list[str] = []

    oversize: list[str] = []
    outliers: list[tuple[str, int]] = []
    scene0_tris_list: list[int] = []
    orphan_lod_meshes = 0
    orphan_lod_tris = 0
    flat_materials: list[str] = []
    untextured_glbs: list[str] = []
    total_materials = 0
    full_pbr_glbs = 0
    by_sha256: dict[str, list[str]] = collections.defaultdict(list)
    measured_bounds: dict[str, tuple[list[float], list[float], float]] = {}

    # Preload fixture_catalog model set & tier map for floor-origin + FAB-LOD / FAB-COL checks
    cat_models: set[str] = set()
    cat_family_models: dict[str, set[str]] = collections.defaultdict(set)
    cat_model_to_family: dict[str, str] = {}
    cat_path = kits_dir / "fixture_catalog.json"
    cat_doc = json.loads(cat_path.read_text(encoding="utf-8")) if cat_path.is_file() else {}
    for fam_id, fam in cat_doc.get("families", {}).items():
        for tier in fam.get("tiers", {}).values():
            mrel = tier["model"]
            cat_models.add(mrel)
            cat_family_models[fam_id].add(mrel)
            cat_model_to_family[mrel] = fam_id
    for sock in cat_doc.get("surface_sockets", []):
        cat_models.add(sock["model"])
    for prop in cat_doc.get("prop_bases", []):
        cat_models.add(prop["model"])

    kit_manifest_models: set[str] = set()
    for cname in ("coastal.json", "survey.json"):
        cpath = kits_dir / cname
        if cpath.is_file():
            cdata = json.loads(cpath.read_text(encoding="utf-8"))
            for st in cdata.get("styles", {}).values():
                if st.get("model"):
                    kit_manifest_models.add(st["model"])

    char_manifest_models: set[str] = set()
    char_manifest_path = kits_dir / "characters" / "character_manifest.json"
    if char_manifest_path.is_file():
        cm_doc = json.loads(char_manifest_path.read_text(encoding="utf-8"))
        for body_entry in cm_doc.get("bodies", {}).values():
            if isinstance(body_entry, dict) and body_entry.get("asset_path"):
                char_manifest_models.add(body_entry["asset_path"])
        wardrobe_sec = cm_doc.get("wardrobe", {})
        for lod_key in ("lod0", "lod1", "lod2", "lod3"):
            w_entry = wardrobe_sec.get(lod_key)
            if isinstance(w_entry, dict) and w_entry.get("asset_path"):
                char_manifest_models.add(w_entry["asset_path"])
        vat_sec = cm_doc.get("vat", {})
        if isinstance(vat_sec, dict) and vat_sec.get("mesh_asset_path"):
            char_manifest_models.add(vat_sec["mesh_asset_path"])

    fab_enabled = args.fab_audit is not None
    ktx2_dim_cache: dict[pathlib.Path, tuple[int, int, int, int]] = {}
    fab_per_glb_raw: dict[str, dict] = {}
    all_rel_glbs = {p.relative_to(assets_dir).as_posix() for p in glbs}
    openpbr_wet_sheen_fams = parse_openpbr_wet_sheen_families(repo) if fab_enabled else set()

    for glb in glbs:
        rel_glb = glb.relative_to(assets_dir).as_posix()
        if rel_glb in RETIRED_DEAD_GLBS:
            retired_dead_glbs_found.append(rel_glb)
        raw_bytes = glb.read_bytes()
        sz = len(raw_bytes)
        by_sha256[hashlib.sha256(raw_bytes).hexdigest()].append(rel_glb)
        if sz >= MAX_FILE_BYTES:
            oversize.append(f"{rel_glb} ({sz} B)")
        try:
            g, bin_mv = parse_glb(glb)
        except Exception as exc:
            errors.append(f"{rel_glb}: {exc}")
            continue

        is_char_dir = rel_glb.startswith("kits/characters/")
        has_skin = bool(g.get("skins"))
        mats = g.get("materials", [])
        total_materials += len(mats)
        normal_mat_indices: set[int] = set()
        tileable_mat_indices: set[int] = set()
        has_bc = has_mr = has_nrm = False
        glb_has_any_tex = False

        # Per-GLB UE Fab 9-dimension accumulators (active only when --fab-audit is passed)
        fab_max_tex_px = 0
        fab_mat_bc_dims: dict[int, tuple[int, int]] = {}
        fab_pbr_hard_errs = 0
        fab_non_binary_metal = 0
        fab_crushed_albedo = 0
        fab_bound_fams: set[str] = set()
        fab_generic_names: list[str] = []
        fab_texel_samples: list[float] = []
        fab_area3d_m2_sum = 0.0
        fab_uv_tex_px2_sum = 0.0
        fab_uv_stretch_samples: list[float] = []
        fab_has_uv1 = False
        fab_missing_uv0_prims = 0
        fab_degen_uv0_tris = 0
        fab_flipped_tris = 0
        fab_double_ao_prims = 0
        fab_unreferenced_verts = 0
        fab_bad_weight_verts = 0
        fab_max_weight_err = 0.0
        fab_bad_joint_verts = 0
        fab_missing_skin_attrs = 0
        fab_floating_floor = False
        fab_lin_paths: list[pathlib.Path] = []

        used_mat_indices = {
            pr["material"]
            for m in g.get("meshes", [])
            for pr in m.get("primitives", [])
            if "material" in pr
        }
        if not is_char_dir and not has_skin and len(used_mat_indices) < len(mats):
            unused_mat_glbs.append(f"{rel_glb} ({len(mats) - len(used_mat_indices)} unused)")

        for mi, m in enumerate(mats):
            pbr = m.get("pbrMetallicRoughness", {})
            bc = tex_uri(g, pbr.get("baseColorTexture"))
            mr = tex_uri(g, pbr.get("metallicRoughnessTexture"))
            ao = tex_uri(g, m.get("occlusionTexture"))
            nm = tex_uri(g, m.get("normalTexture"))
            em = tex_uri(g, m.get("emissiveTexture"))
            mat_name = m.get("name", f"mat[{mi}]")

            if not (bc or mr or ao or nm or em):
                flat_materials.append(f"{rel_glb}:{mat_name}")
            else:
                glb_has_any_tex = True

            # Gate (a): per-material full PBR + AO == ARM + roughnessFactor == 1.0
            if not (bc and mr and nm and ao):
                incomplete_pbr_mats.append(f"{rel_glb}:{mat_name} (bc={bool(bc)},mr={bool(mr)},nm={bool(nm)},ao={bool(ao)})")
                fab_pbr_hard_errs += 1
            if mr and ao and mr != ao:
                ao_ne_arm_mats.append(f"{rel_glb}:{mat_name} (mr={mr}, ao={ao})")
                fab_pbr_hard_errs += 1
            if mr and pbr.get("roughnessFactor", 1.0) != 1.0:
                double_rough_mats.append(f"{rel_glb}:{mat_name} (rf={pbr.get('roughnessFactor')})")
                fab_pbr_hard_errs += 1

            for uri in (bc, mr, ao, nm, em):
                if uri and not uri.startswith("data:"):
                    p = (glb.parent / uri).resolve()
                    if p.is_relative_to(assets_dir):
                        glb_referenced_ktx2.add(p.relative_to(assets_dir).as_posix())
                    if fab_enabled and p.exists():
                        tw, th, _, _ = read_ktx2_dims_cached(p, ktx2_dim_cache)
                        if max(tw, th) > fab_max_tex_px:
                            fab_max_tex_px = max(tw, th)

            if bc:
                has_bc = True
                p = (glb.parent / bc).resolve()
                base_uris.add(p)
                if not p.exists():
                    missing_uris.append(f"{rel_glb}:baseColor:{bc}")
                elif fab_enabled:
                    tw, th, _, _ = read_ktx2_dims_cached(p, ktx2_dim_cache)
                    if tw > 0 and th > 0:
                        fab_mat_bc_dims[mi] = (tw, th)
                bc_name = pathlib.Path(bc).name
                if "shared_pbr" in bc and not bc_name.startswith(("emb_", "char_")):
                    tileable_mat_indices.add(mi)
                    if fab_enabled:
                        stem = re.sub(r"-(?:Diffuse|nor_gl|normal|arm|depth|bark|spray)\.ktx2$", "", bc_name)
                        fab_bound_fams.add(stem)
            if em:
                p = (glb.parent / em).resolve()
                base_uris.add(p)
                if not p.exists():
                    missing_uris.append(f"{rel_glb}:emissive:{em}")
            for slot, uri in (("mr", mr), ("ao", ao), ("nrm", nm)):
                if not uri:
                    continue
                if slot == "mr":
                    has_mr = True
                if slot == "nrm":
                    has_nrm = True
                    normal_mat_indices.add(mi)
                p = (glb.parent / uri).resolve()
                lin_uris.setdefault(p, set()).add(slot)
                if fab_enabled:
                    fab_lin_paths.append(p)
                if not p.exists():
                    missing_uris.append(f"{rel_glb}:{slot}:{uri}")

            # Gate (b): semantic PBR physics rules
            tok = re.sub(r"[_-]+", " ", mat_name.lower())
            mf = float(pbr.get("metallicFactor", 0.0) or 0.0)
            bc_name = pathlib.Path(bc).name if bc else ""
            mr_name = pathlib.Path(mr).name if mr else ""
            if fab_enabled:
                if _RE_GENERIC_DCC_NAME.match(mat_name.strip()):
                    fab_generic_names.append(f"material:{mat_name}")
                if 0.05 < mf < 0.90:
                    fab_non_binary_metal += 1
                bcf = pbr.get("baseColorFactor")
                em_f_chk = m.get("emissiveFactor") or [0.0, 0.0, 0.0]
                if bcf and max(float(c) for c in bcf[:3]) < 0.04 and max(float(c) for c in em_f_chk) <= 0.0:
                    fab_crushed_albedo += 1
            sem_err_before = len(semantic_errors)
            if "painted-metal-" in bc_name or "painted-metal-" in mr_name:
                if mf > 0.05:
                    semantic_errors.append(f"{rel_glb}:{mat_name}: painted-metal M={mf} > 0.05")
            if _RE_DIELECTRIC_MAT.search(tok) and not _RE_CONDUCTOR_HINT.search(tok):
                if mf > 0.05:
                    semantic_errors.append(f"{rel_glb}:{mat_name}: dielectric M={mf} > 0.05")
            if _RE_TRUE_GLASS.search(tok) and not _RE_TRUE_MIRROR.search(tok):
                if any(bad in bc_name or bad in mr_name for bad in ("porcelain-", "brushed-aluminum-", "rubber-")):
                    semantic_errors.append(f"{rel_glb}:{mat_name}: glass bound to {bc_name}/{mr_name}")
            if _RE_TRUE_MIRROR.search(tok) and "edge" not in tok:
                if "mirror-glass-" not in mr_name or mf < 0.90:
                    semantic_errors.append(f"{rel_glb}:{mat_name}: mirror requires mirror-glass ARM & M>=0.90 (got {mr_name}, M={mf})")
            if _RE_ACTIVE_EMISSIVE_OPTIC.search(tok):
                em_f = m.get("emissiveFactor") or [0.0, 0.0, 0.0]
                if max(float(c) for c in em_f) <= 0.0:
                    semantic_errors.append(f"{rel_glb}:{mat_name}: active headlamp/CRT/LED has zero emissiveFactor")
                if any(bad in mr_name for bad in ("porcelain-", "rubber-", "aged-wood-")):
                    semantic_errors.append(f"{rel_glb}:{mat_name}: optic bound to {mr_name}")
            if glb.name == "prop_woven_market_tote.glb" and mat_name == "mat_market_produce" and "porcelain-" in mr_name:
                semantic_errors.append(f"{rel_glb}:{mat_name}: produce bound to glossy porcelain")
            if len(semantic_errors) > sem_err_before:
                fab_pbr_hard_errs += len(semantic_errors) - sem_err_before

        if mats and not glb_has_any_tex:
            untextured_glbs.append(rel_glb)
        if has_bc and has_mr and has_nrm:
            full_pbr_glbs += 1
        elif has_bc and has_mr and not has_nrm:
            missing_normals.append(rel_glb)

        nodes = g.get("nodes", [])
        scenes = g.get("scenes", [])
        used_meshes = {n["mesh"] for n in nodes if "mesh" in n}
        s0_nodes: list[int] = list(scenes[0].get("nodes", [])) if scenes else []
        s0_visited: set[int] = set()
        while s0_nodes:
            ni = s0_nodes.pop()
            if ni in s0_visited:
                continue
            s0_visited.add(ni)
            s0_nodes.extend(nodes[ni].get("children", []))
        s0_tris = 0
        for ni in s0_visited:
            if "mesh" in nodes[ni]:
                s0_tris += mesh_tris(g, nodes[ni]["mesh"])
        scene0_tris_list.append(s0_tris)
        if s0_tris > OUTLIER_TRIS:
            outliers.append((rel_glb, s0_tris))

        # Scene-0 bounds for manifest parity & floor-origin guard
        bnds = scene0_bounds(g, bin_mv)
        if bnds is not None:
            measured_bounds[rel_glb] = bnds
            min_y = bnds[0][1]
            if (
                rel_glb not in cat_models
                and rel_glb not in INTENTIONAL_ELEVATED_FLOOR_GAP_MODELS
                and FLOOR_ORIGIN_TOL_M < min_y < 0.30
            ):
                floating_floor_assets.append(f"{rel_glb} (min_y={min_y:+.4f} m)")
                fab_floating_floor = True

        # Geometry gates (c), (d), (e) + optional UE Fab 9-dimension geometry/UV/texel/rig audit
        skin_joint_count = len(g["skins"][0].get("joints", [])) if has_skin else 0
        for mi, m in enumerate(g.get("meshes", [])):
            if fab_enabled and _RE_GENERIC_DCC_NAME.match(m.get("name", "").strip()):
                fab_generic_names.append(f"mesh:{m.get('name', '')}")
            for pi, prim in enumerate(m.get("primitives", [])):
                attrs = prim.get("attributes", {})
                for ak in attrs:
                    if ak.startswith("COLOR_") and ak != "COLOR_0":
                        unsupported_color_attrs.append(f"{rel_glb}:m{mi}p{pi}:{ak}")
                if "TEXCOORD_0" not in attrs:
                    missing_uv0.append(f"{rel_glb}:mesh[{mi}].prim[{pi}]")
                    fab_missing_uv0_prims += 1
                if fab_enabled and "TEXCOORD_1" in attrs:
                    fab_has_uv1 = True
                if prim.get("material") in normal_mat_indices and "TANGENT" not in attrs:
                    missing_tangents.append(f"{rel_glb}:mesh[{mi}].prim[{pi}]")

                if "POSITION" not in attrs:
                    continue
                pos = read_accessor_tuples(g, bin_mv, attrs["POSITION"])
                if "indices" in prim:
                    idx = [r[0] for r in read_accessor_tuples(g, bin_mv, prim["indices"])]
                    if fab_enabled:
                        unreferenced = len(pos) - len(set(idx))
                        if unreferenced > 0:
                            fab_unreferenced_verts += unreferenced
                else:
                    idx = list(range(len(pos)))

                # FAB-RIG: JOINTS_0 / WEIGHTS_0 normalization |sum - 1.0| < 1e-3
                if fab_enabled and has_skin:
                    if "JOINTS_0" not in attrs or "WEIGHTS_0" not in attrs:
                        fab_missing_skin_attrs += 1
                    else:
                        j_rows = read_accessor_tuples(g, bin_mv, attrs["JOINTS_0"])
                        w_acc = g["accessors"][attrs["WEIGHTS_0"]]
                        w_rows = read_accessor_tuples(g, bin_mv, attrs["WEIGHTS_0"])
                        w_scale = 1.0
                        if w_acc["componentType"] == 5121:
                            w_scale = 1.0 / 255.0
                        elif w_acc["componentType"] == 5123:
                            w_scale = 1.0 / 65535.0
                        for jrow, wrow in zip(j_rows, w_rows):
                            w0, w1, w2, w3 = (
                                wrow[0] * w_scale,
                                wrow[1] * w_scale,
                                wrow[2] * w_scale,
                                wrow[3] * w_scale,
                            )
                            w_err = abs((w0 + w1 + w2 + w3) - 1.0)
                            if w_err > fab_max_weight_err:
                                fab_max_weight_err = w_err
                            if w_err >= 1e-3:
                                fab_bad_weight_verts += 1
                            for ji, wi in zip(jrow, (w0, w1, w2, w3)):
                                if wi > 1e-6 and (ji < 0 or ji >= skin_joint_count):
                                    fab_bad_joint_verts += 1
                                    break

                # Tangent unit-length check
                if "TANGENT" in attrs:
                    tans = read_accessor_tuples(g, bin_mv, attrs["TANGENT"])
                    bad_t = 0
                    for tx, ty, tz, tw in tans:
                        if not (math.isfinite(tx) and math.isfinite(ty) and math.isfinite(tz) and math.isfinite(tw)):
                            bad_t += 1
                            continue
                        tl = math.sqrt(tx * tx + ty * ty + tz * tz)
                        if abs(tl - 1.0) > 0.05 or round(tw, 2) not in (-1.0, 1.0):
                            bad_t += 1
                    if bad_t > 0:
                        bad_tangents.append(f"{rel_glb}:m{mi}p{pi} ({bad_t} verts)")

                # COLOR_0 double-AO guard
                if glb.name not in PRESERVE_COLOR0_FILES and "COLOR_0" in attrs:
                    c_acc = g["accessors"][attrs["COLOR_0"]]
                    cols = read_accessor_tuples(g, bin_mv, attrs["COLOR_0"])
                    scale_c = 1.0
                    if c_acc.get("normalized"):
                        if c_acc["componentType"] == 5121:
                            scale_c = 1.0 / 255.0
                        elif c_acc["componentType"] == 5123:
                            scale_c = 1.0 / 65535.0
                    max_chroma = 0.0
                    min_grey = 2.0
                    for row in cols:
                        r, gr, b = row[0] * scale_c, row[1] * scale_c, row[2] * scale_c
                        ch = max(r, gr, b) - min(r, gr, b)
                        if ch > max_chroma:
                            max_chroma = ch
                        lo = min(r, gr, b)
                        if lo < min_grey:
                            min_grey = lo
                    if max_chroma <= 0.025 and min_grey < MIN_AO_GREY:
                        double_ao_prims.append(f"{rel_glb}:m{mi}p{pi} (min_grey={min_grey:.3f})")
                        fab_double_ao_prims += 1

                # Degenerate UV0, tileable UV density, Fab texel density (px/cm), UV stretch & flipped normals
                uvs = read_accessor_tuples(g, bin_mv, attrs["TEXCOORD_0"]) if "TEXCOORD_0" in attrs else None
                nrms = read_accessor_tuples(g, bin_mv, attrs["NORMAL"]) if (not has_skin and "NORMAL" in attrs) else None
                prim_mat = prim.get("material")
                is_tile = (not has_skin) and (prim_mat in tileable_mat_indices)
                bc_dims = fab_mat_bc_dims.get(prim_mat) if (fab_enabled and prim_mat is not None) else None
                bc_px_scale = (math.sqrt(bc_dims[0] * bc_dims[1]) / 100.0) if bc_dims else 0.0
                bc_area_px2 = float(bc_dims[0] * bc_dims[1]) if bc_dims else 0.0

                zero_uv_tris = 0
                flipped_tris = 0
                dens_vals: list[float] = []
                n_idx = len(idx) - (len(idx) % 3)
                for k in range(0, n_idx, 3):
                    i0, i1, i2 = idx[k], idx[k + 1], idx[k + 2]
                    x0, y0, z0 = pos[i0]
                    x1, y1, z1 = pos[i1]
                    x2, y2, z2 = pos[i2]
                    ax, ay, az = x1 - x0, y1 - y0, z1 - z0
                    bx, by, bz = x2 - x0, y2 - y0, z2 - z0
                    cx = ay * bz - az * by
                    cy = az * bx - ax * bz
                    cz = ax * by - ay * bx
                    c_len = math.sqrt(cx * cx + cy * cy + cz * cz)
                    area3d = 0.5 * c_len
                    if area3d <= 1e-10:
                        continue
                    if uvs is not None:
                        u0, v0 = uvs[i0]
                        u1, v1 = uvs[i1]
                        u2, v2 = uvs[i2]
                        uv_area = 0.5 * abs((u1 - u0) * (v2 - v0) - (v1 - v0) * (u2 - u0))
                        if uv_area < 1e-10:
                            zero_uv_tris += 1
                        else:
                            uv_per_m = math.sqrt(uv_area / area3d)
                            if is_tile:
                                dens_vals.append(uv_per_m)
                            if fab_enabled and bc_px_scale > 0.0:
                                fab_texel_samples.append(uv_per_m * bc_px_scale)
                                fab_area3d_m2_sum += area3d
                                fab_uv_tex_px2_sum += uv_area * bc_area_px2
                            if fab_enabled:
                                e01 = math.sqrt(ax * ax + ay * ay + az * az)
                                e02 = math.sqrt(bx * bx + by * by + bz * bz)
                                dx12, dy12, dz12 = x2 - x1, y2 - y1, z2 - z1
                                e12 = math.sqrt(dx12 * dx12 + dy12 * dy12 + dz12 * dz12)
                                u01 = math.hypot(u1 - u0, v1 - v0)
                                u02 = math.hypot(u2 - u0, v2 - v0)
                                u12 = math.hypot(u2 - u1, v2 - v1)
                                ratios = [
                                    ue / pe
                                    for ue, pe in ((u01, e01), (u02, e02), (u12, e12))
                                    if pe > 1e-7 and ue > 1e-9
                                ]
                                if len(ratios) >= 2:
                                    fab_uv_stretch_samples.append(max(ratios) / min(ratios))
                    if nrms is not None:
                        nx = nrms[i0][0] + nrms[i1][0] + nrms[i2][0]
                        ny = nrms[i0][1] + nrms[i1][1] + nrms[i2][1]
                        nz = nrms[i0][2] + nrms[i1][2] + nrms[i2][2]
                        nl = math.sqrt(nx * nx + ny * ny + nz * nz)
                        if nl > 1e-10 and (cx * nx + cy * ny + cz * nz) / (c_len * nl) < -0.1:
                            flipped_tris += 1

                if zero_uv_tris > 0:
                    degen_uv0.append(f"{rel_glb}:m{mi}p{pi} ({zero_uv_tris}/{n_idx // 3} tris)")
                    fab_degen_uv0_tris += zero_uv_tris
                if is_tile and dens_vals and statistics.median(dens_vals) > MAX_TILEABLE_UV_DENSITY:
                    uv_density_outliers.append(f"{rel_glb}:m{mi}p{pi} ({statistics.median(dens_vals):.1f} uv/m)")
                if flipped_tris > 0:
                    flipped_normal_prims.append(f"{rel_glb}:m{mi}p{pi} ({flipped_tris}/{n_idx // 3} tris)")
                    fab_flipped_tris += flipped_tris

            if mi not in used_meshes and "_lod" in m.get("name", "").lower():
                orphan_lod_meshes += 1
                orphan_lod_tris += mesh_tris(g, mi)

        if fab_enabled:
            ubx = ucp = ucx = 0
            for nd in nodes:
                nname = nd.get("name", "").strip()
                if nname.startswith("UBX_"):
                    ubx += 1
                elif nname.startswith("UCP_"):
                    ucp += 1
                elif nname.startswith("UCX_"):
                    ucx += 1
                elif _RE_GENERIC_DCC_NAME.match(nname):
                    fab_generic_names.append(f"node:{nname}")

            # LOD chain detection: internal _lod meshes, sibling _lod0/1/2 files, or catalog base+detailed tiers
            lod_levels: set[str] = {"LOD0"}
            for m in g.get("meshes", []):
                ml = m.get("name", "").lower()
                if "_lod1" in ml:
                    lod_levels.add("LOD1")
                if "_lod2" in ml:
                    lod_levels.add("LOD2")
                if "_lod3" in ml:
                    lod_levels.add("LOD3")
            # Normalize sibling LOD family stem across `_lod[0-3]`, `_sculpt`, `_sculpt_lod[0-3]`, and `_vat` suffixes
            lod_stem = re.sub(r"(?:_(?:sculpt|vat))?(?:_lod[0-3])?\.glb$", "", rel_glb, flags=re.I)
            own_lod_m = re.search(r"_lod([0-3])\.glb$", rel_glb, flags=re.I)
            if own_lod_m:
                lod_levels.add(f"LOD{own_lod_m.group(1)}")
            elif rel_glb.lower().endswith("_vat.glb"):
                lod_levels.add("LOD3")
            for lvl in (0, 1, 2, 3):
                for variant_suffix in (f"_lod{lvl}.glb", f"_sculpt_lod{lvl}.glb"):
                    cand = f"{lod_stem}{variant_suffix}"
                    if cand in all_rel_glbs and cand != rel_glb:
                        lod_levels.add(f"LOD{lvl}")
            if f"{lod_stem}_sculpt.glb" in all_rel_glbs and f"{lod_stem}_sculpt.glb" != rel_glb:
                lod_levels.add("LOD0")
            if f"{lod_stem}_vat.glb" in all_rel_glbs and f"{lod_stem}_vat.glb" != rel_glb:
                lod_levels.add("LOD3")
            fam_id = cat_model_to_family.get(rel_glb)
            if fam_id and len(cat_family_models.get(fam_id, set())) >= 2:
                lod_levels.add("LOD1")

            b_mn_mx = (bnds[0], bnds[1]) if bnds is not None else accessor_bounds_fallback(g)
            dims_m = (
                [
                    round(b_mn_mx[1][0] - b_mn_mx[0][0], 4),
                    round(b_mn_mx[1][2] - b_mn_mx[0][2], 4),
                    round(b_mn_mx[1][1] - b_mn_mx[0][1], 4),
                ]
                if b_mn_mx is not None
                else [0.0, 0.0, 0.0]
            )
            min_y_val = round(b_mn_mx[0][1], 4) if b_mn_mx is not None else None
            fab_per_glb_raw[rel_glb] = {
                "file_bytes": sz,
                "asset_type": classify_fab_asset_type(rel_glb, g, rel_glb in cat_models),
                "max_tex_px": fab_max_tex_px,
                "fab_tier": fab_tier_from_px(fab_max_tex_px),
                "scene0_tris": s0_tris,
                "material_count": len(mats),
                "pbr_hard_errs": fab_pbr_hard_errs,
                "non_binary_metal": fab_non_binary_metal,
                "crushed_albedo": fab_crushed_albedo,
                "double_ao_prims": fab_double_ao_prims,
                "bound_ontology_families": sorted(fab_bound_fams),
                "openpbr_wet_sheen_families": sorted(fab_bound_fams & openpbr_wet_sheen_fams),
                "lin_paths": fab_lin_paths,
                "texel_median_px_cm": round(statistics.median(fab_texel_samples), 3) if fab_texel_samples else 0.0,
                "texel_weighted_px_cm": (
                    round(math.sqrt(fab_uv_tex_px2_sum / (fab_area3d_m2_sum * 10000.0)), 3)
                    if fab_area3d_m2_sum > 1e-10 and fab_uv_tex_px2_sum > 0.0
                    else 0.0
                ),
                "missing_uv0_prims": fab_missing_uv0_prims,
                "degen_uv0_tris": fab_degen_uv0_tris,
                "has_uv1": fab_has_uv1,
                "uv_stretch_median": round(statistics.median(fab_uv_stretch_samples), 3) if fab_uv_stretch_samples else 1.0,
                "uv_stretch_p95": (
                    round(sorted(fab_uv_stretch_samples)[int(0.95 * (len(fab_uv_stretch_samples) - 1))], 3)
                    if fab_uv_stretch_samples
                    else 1.0
                ),
                "dimensions_m": dims_m,
                "min_y_m": min_y_val,
                "floating_floor": fab_floating_floor,
                "flipped_tris": fab_flipped_tris,
                "unreferenced_verts": fab_unreferenced_verts,
                "generic_dcc_names": sorted(set(fab_generic_names)),
                "lod_levels": sorted(lod_levels),
                "ubx_count": ubx,
                "ucp_count": ucp,
                "ucx_count": ucx,
                "in_catalog": rel_glb in cat_models,
                "in_kit_manifest": rel_glb in kit_manifest_models,
                "in_character_manifest": rel_glb in char_manifest_models,
                "has_skin": has_skin,
                "skin_joint_count": skin_joint_count,
                "bad_weight_verts": fab_bad_weight_verts,
                "max_weight_err": round(fab_max_weight_err, 6),
                "bad_joint_verts": fab_bad_joint_verts,
                "missing_skin_attrs": fab_missing_skin_attrs,
            }

    # Gate (f): manifest AABB parity for fixture_catalog.json (surface_sockets + prop_bases) & coastal/survey.json
    for sock in cat_doc.get("surface_sockets", []):
        b = measured_bounds.get(sock["model"])
        if not b:
            manifest_aabb_errors.append(f"fixture_catalog:surface_sockets.{sock['id']} missing bounds for {sock['model']}")
            continue
        mn, mx, _ = b
        if abs(mn[1] - float(sock["base_min_y_m"])) > MANIFEST_AABB_TOL_M:
            manifest_aabb_errors.append(f"fixture_catalog:surface_sockets.{sock['id']} base_min_y drift {mn[1]:.4f} vs {sock['base_min_y_m']}")
        if abs(mx[1] - float(sock["socket_y_m"])) > MANIFEST_AABB_TOL_M:
            manifest_aabb_errors.append(f"fixture_catalog:surface_sockets.{sock['id']} socket_y drift {mx[1]:.4f} vs {sock['socket_y_m']}")
    for prop in cat_doc.get("prop_bases", []):
        b = measured_bounds.get(prop["model"])
        if not b:
            manifest_aabb_errors.append(f"fixture_catalog:prop_bases.{prop['id']} missing bounds for {prop['model']}")
            continue
        mn, mx, _ = b
        h = mx[1] - mn[1]
        rad = math.hypot(0.5 * (mx[0] - mn[0]), 0.5 * (mx[2] - mn[2]))
        if (
            abs(mn[1] - float(prop["base_min_y_m"])) > MANIFEST_AABB_TOL_M
            or abs(h - float(prop["height_m"])) > MANIFEST_AABB_TOL_M
            or abs(rad - float(prop["radius_xz_m"])) > MANIFEST_AABB_TOL_M
        ):
            manifest_aabb_errors.append(
                f"fixture_catalog:prop_bases.{prop['id']} drift min_y={mn[1]:.4f}/{prop['base_min_y_m']} "
                f"h={h:.4f}/{prop['height_m']} r={rad:.4f}/{prop['radius_xz_m']}"
            )
    for cname in ("coastal.json", "survey.json"):
        cpath = kits_dir / cname
        if not cpath.is_file():
            continue
        cdata = json.loads(cpath.read_text(encoding="utf-8"))
        for sid, st in cdata.get("styles", {}).items():
            mrel = st.get("model")
            if not mrel:
                continue
            b = measured_bounds.get(mrel)
            if not b:
                manifest_aabb_errors.append(f"{cname}:{sid} missing model {mrel}")
                continue
            mn, mx, _ = b
            actual = [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]]
            for ax, e, a in zip("XYZ", st["size"], actual):
                if abs(float(e) - a) > MANIFEST_AABB_TOL_M:
                    manifest_aabb_errors.append(f"{cname}:{sid} {ax}={e} != actual {a:.4f}")

    # Linear slot sRGB check
    srgb_linear_errors: list[str] = []
    srgb_bad_paths: set[pathlib.Path] = set()
    for p, slots in sorted(lin_uris.items()):
        if p in base_uris or not p.exists() or p.suffix.lower() != ".ktx2":
            continue
        hdr = p.read_bytes()
        if len(hdr) < 64:
            continue
        vk = struct.unpack_from("<I", hdr, 12)[0]
        doff, dlen = struct.unpack_from("<II", hdr, 48)
        tf = hdr[doff + 14] if dlen >= 16 and doff + 15 <= len(hdr) else 0
        if vk in (43, 146) or tf == 2:
            srgb_linear_errors.append(f"{p.name} slots={sorted(slots)} vk={vk} dfd_tf={tf}")
            srgb_bad_paths.add(p)

    duplicate_glb_groups = sorted(
        (sorted(paths) for paths in by_sha256.values() if len(paths) > 1),
        key=lambda grp: grp[0],
    )

    rust_glb_refs_count = 0
    missing_rust_glb_refs: list[str] = []
    orphan_ktx2: list[str] = []
    gitkeeps: list[str] = []
    stray_raw_images: list[str] = []
    if not args.skip_rust_check:
        live_rs_code, glb_refs = load_live_rust_code(repo)
        rust_glb_refs_count, missing_rust_glb_refs = cross_check_rust_glb_refs(repo, glb_refs)
        orphan_ktx2, gitkeeps, stray_raw_images = check_orphan_ktx2_and_strays(
            repo, assets_dir, kits_dir, glb_referenced_ktx2, live_rs_code
        )

    v3_char_vat_errors = check_v3_character_and_vat_parity(assets_dir)
    ontology_family_count, ontology_errors = (
        (0, [])
        if args.skip_rust_check
        else check_material_ontology_parity(repo, assets_dir, glb_referenced_ktx2)
    )

    if oversize:
        errors.append(f"oversize >=10MiB: {len(oversize)} ({oversize[:3]})")
    if missing_uris:
        errors.append(f"missing external URIs: {len(missing_uris)} ({missing_uris[:3]})")
    if srgb_linear_errors:
        errors.append(f"sRGB KTX2 on linear PBR slot: {len(srgb_linear_errors)} ({srgb_linear_errors[:5]})")
    if missing_tangents:
        errors.append(f"normal-mapped primitives missing TANGENT: {len(missing_tangents)} ({missing_tangents[:3]})")
    if bad_tangents:
        errors.append(f"invalid/non-unit TANGENT primitives: {len(bad_tangents)} ({bad_tangents[:5]})")
    if args.strict_missing_normal and missing_normals:
        errors.append(f"baseColor+MR GLBs missing normalTexture: {len(missing_normals)} ({missing_normals[:5]})")
    if incomplete_pbr_mats:
        errors.append(f"materials missing full bc+nrm+arm+ao PBR: {len(incomplete_pbr_mats)} ({incomplete_pbr_mats[:5]})")
    if ao_ne_arm_mats:
        errors.append(f"materials with occlusionTexture != metallicRoughnessTexture: {len(ao_ne_arm_mats)} ({ao_ne_arm_mats[:5]})")
    if double_rough_mats:
        errors.append(f"materials with metallicRoughnessTexture and roughnessFactor != 1.0: {len(double_rough_mats)} ({double_rough_mats[:5]})")
    if unused_mat_glbs:
        errors.append(f"non-character GLBs with unused internal materials: {len(unused_mat_glbs)} ({unused_mat_glbs[:5]})")
    if semantic_errors:
        errors.append(f"semantic PBR/dielectric/glass/mirror/optic violations: {len(semantic_errors)} ({semantic_errors[:5]})")
    if untextured_glbs:
        errors.append(f"completely untextured GLBs: {len(untextured_glbs)} ({untextured_glbs[:5]})")
    if len(flat_materials) > args.max_flat_materials:
        errors.append(
            f"flat untextured materials {len(flat_materials)} > budget {args.max_flat_materials} "
            f"({flat_materials[:5]})"
        )
    if missing_uv0:
        errors.append(f"primitives missing TEXCOORD_0: {len(missing_uv0)} ({missing_uv0[:5]})")
    if degen_uv0:
        errors.append(f"primitives with degenerate zero-area UV0 triangles: {len(degen_uv0)} ({degen_uv0[:5]})")
    if uv_density_outliers:
        errors.append(f"tileable shared_pbr primitives with UV density > {MAX_TILEABLE_UV_DENSITY} uv/m: {len(uv_density_outliers)} ({uv_density_outliers[:5]})")
    if flipped_normal_prims:
        errors.append(f"non-skinned primitives with flipped normals: {len(flipped_normal_prims)} ({flipped_normal_prims[:5]})")
    if unsupported_color_attrs:
        errors.append(f"unsupported COLOR_1/2 vertex attributes: {len(unsupported_color_attrs)} ({unsupported_color_attrs[:5]})")
    if double_ao_prims:
        errors.append(f"double/triple-baked COLOR_0 AO (min_grey < {MIN_AO_GREY}): {len(double_ao_prims)} ({double_ao_prims[:5]})")
    if floating_floor_assets:
        errors.append(f"uncompensated floating floor assets (min_y > {FLOOR_ORIGIN_TOL_M} m): {len(floating_floor_assets)} ({floating_floor_assets[:5]})")
    if manifest_aabb_errors:
        errors.append(f"manifest AABB parity violations: {len(manifest_aabb_errors)} ({manifest_aabb_errors[:5]})")
    if duplicate_glb_groups:
        errors.append(f"byte-identical duplicate GLB groups: {len(duplicate_glb_groups)} ({duplicate_glb_groups[:3]})")
    if missing_rust_glb_refs:
        errors.append(
            f"missing Rust string-literal kits/.../*.glb refs: {len(missing_rust_glb_refs)} "
            f"({missing_rust_glb_refs[:5]})"
        )
    if retired_dead_glbs_found:
        errors.append(f"retired dead GLBs present: {retired_dead_glbs_found}")
    if orphan_ktx2:
        errors.append(f"unreferenced orphan KTX2 files: {len(orphan_ktx2)} ({orphan_ktx2[:5]})")
    if gitkeeps:
        errors.append(f"placeholder .gitkeep files under assets/kits/: {gitkeeps}")
    if stray_raw_images:
        errors.append(f"stray unmipmapped PNG/JPG files under assets/kits/: {stray_raw_images[:5]}")
    if v3_char_vat_errors:
        errors.append(f"v3 character / VAT parity violations: {len(v3_char_vat_errors)} ({v3_char_vat_errors[:5]})")
    if ontology_errors:
        errors.append(f"material ontology parity violations: {len(ontology_errors)} ({ontology_errors[:5]})")

    outliers.sort(key=lambda kv: -kv[1])
    report = {
        "ok": len(errors) == 0,
        "glb_count": len(glbs),
        "full_pbr_glbs": full_pbr_glbs,
        "untextured_glbs": untextured_glbs,
        "total_materials": total_materials,
        "flat_materials": len(flat_materials),
        "incomplete_pbr_materials": len(incomplete_pbr_mats),
        "ao_ne_arm_materials": len(ao_ne_arm_mats),
        "double_roughness_materials": len(double_rough_mats),
        "unused_material_glbs": len(unused_mat_glbs),
        "semantic_violations": len(semantic_errors),
        "missing_uv0": len(missing_uv0),
        "degen_uv0_prims": len(degen_uv0),
        "uv_density_outliers": len(uv_density_outliers),
        "flipped_normal_prims": len(flipped_normal_prims),
        "bad_tangent_prims": len(bad_tangents),
        "unsupported_color_attrs": len(unsupported_color_attrs),
        "double_ao_prims": len(double_ao_prims),
        "floating_floor_assets": len(floating_floor_assets),
        "manifest_aabb_errors": len(manifest_aabb_errors),
        "duplicate_glb_groups": duplicate_glb_groups,
        "rust_glb_refs_checked": rust_glb_refs_count,
        "missing_rust_glb_refs": missing_rust_glb_refs,
        "orphan_ktx2": len(orphan_ktx2),
        "gitkeeps": len(gitkeeps),
        "stray_raw_images": len(stray_raw_images),
        "v3_char_vat_errors": len(v3_char_vat_errors),
        "ontology_families": ontology_family_count,
        "ontology_errors": len(ontology_errors),
        "scene0_tris_total": sum(scene0_tris_list),
        "scene0_tris_median": statistics.median(scene0_tris_list),
        "orphan_lod_meshes": orphan_lod_meshes,
        "orphan_lod_tris": orphan_lod_tris,
        "outlier_glbs_gt_10k": [{"glb": k, "tris": v} for k, v in outliers],
        "srgb_linear_violations": len(srgb_linear_errors),
        "missing_uris": len(missing_uris),
        "missing_tangents": len(missing_tangents),
        "missing_normals": missing_normals,
        "oversize_files": oversize,
        "errors": errors,
    }
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(
        f"ASSET_AUDIT ok={report['ok']} glbs={report['glb_count']} full_pbr={full_pbr_glbs} "
        f"mats={total_materials} incomplete_pbr={len(incomplete_pbr_mats)} ao_ne_arm={len(ao_ne_arm_mats)} "
        f"semantic_err={len(semantic_errors)} degen_uv0={len(degen_uv0)} uv_dens_err={len(uv_density_outliers)} "
        f"flipped_nrm={len(flipped_normal_prims)} bad_tan={len(bad_tangents)} col12={len(unsupported_color_attrs)} "
        f"double_ao={len(double_ao_prims)} floating={len(floating_floor_assets)} aabb_err={len(manifest_aabb_errors)} "
        f"orphan_ktx2={len(orphan_ktx2)} stray_raw={len(stray_raw_images)} v3_vat_err={len(v3_char_vat_errors)} "
        f"ontology_fams={ontology_family_count} ontology_err={len(ontology_errors)} "
        f"rust_refs={rust_glb_refs_count} missing_rust_refs={len(missing_rust_glb_refs)} "
        f"scene0_tris={report['scene0_tris_total']}"
    )
    for err in errors:
        print(f"  FAIL: {err}")

    if fab_enabled:
        dim_names = (
            "FAB-TIER",
            "FAB-PBR",
            "FAB-TEXEL",
            "FAB-UV",
            "FAB-GEO",
            "FAB-LOD",
            "FAB-COL",
            "FAB-RIG",
            "FAB-META",
        )
        dim_counts: dict[str, dict[str, int]] = {
            d: {"pass": 0, "warn": 0, "fail": 0} for d in dim_names
        }
        tier_counts: collections.Counter[str] = collections.Counter()
        asset_type_counts: collections.Counter[str] = collections.Counter()
        overall_counts: collections.Counter[str] = collections.Counter()
        all_weighted_texel: list[float] = []
        all_uv_stretch: list[float] = []
        texel_strict_in_band = 0
        texel_under_band = 0
        texel_over_band = 0
        uv1_present_glbs = 0
        orphan_vert_glbs = 0
        generic_name_glbs = 0
        lod_chain_glbs = 0
        catalog_or_ue_col_glbs = 0
        rigged_glbs = 0
        openpbr_covered_glbs = 0
        fab_assets_out: list[dict] = []

        aabb_err_blob = "\n".join(manifest_aabb_errors)
        char_err_blob = "\n".join(v3_char_vat_errors)

        for rel_glb in sorted(fab_per_glb_raw.keys()):
            raw_rec = fab_per_glb_raw[rel_glb]
            atype = raw_rec["asset_type"]
            tier = raw_rec["fab_tier"]
            tris = raw_rec["scene0_tris"]
            dims_m = raw_rec["dimensions_m"]
            max_dim_m = max(dims_m) if dims_m else 0.0
            tier_counts[tier] += 1
            asset_type_counts[atype] += 1

            # 1. FAB-TIER
            tri_class = (
                "low_poly" if tris <= 500
                else ("mid_poly" if tris <= 2500 else ("high_poly" if tris <= 10000 else "hero_dense"))
            )
            st_tier = "pass" if (raw_rec["max_tex_px"] > 0 and raw_rec["file_bytes"] < MAX_FILE_BYTES) else "fail"

            # 2. FAB-PBR
            has_srgb_lin = any(lp in srgb_bad_paths for lp in raw_rec["lin_paths"])
            if raw_rec["openpbr_wet_sheen_families"]:
                openpbr_covered_glbs += 1
            if raw_rec["pbr_hard_errs"] > 0 or raw_rec["double_ao_prims"] > 0 or has_srgb_lin or ontology_errors:
                st_pbr = "fail"
            elif raw_rec["non_binary_metal"] > 0 or raw_rec["crushed_albedo"] > 0:
                st_pbr = "warn"
            else:
                st_pbr = "pass"

            # 3. FAB-TEXEL
            band_name, band_range = FAB_TEXEL_BANDS.get(atype, ("standard_third_person", [2.56, 5.12]))
            td_w = raw_rec["texel_weighted_px_cm"]
            td_m = raw_rec["texel_median_px_cm"]
            if td_w > 0.0:
                all_weighted_texel.append(td_w)
            in_band = (band_range[0] <= td_w <= band_range[1]) or (band_range[0] <= td_m <= band_range[1])
            if in_band:
                texel_strict_in_band += 1
            elif td_w > 0.0 and td_w < band_range[0]:
                texel_under_band += 1
            elif td_w > band_range[1]:
                texel_over_band += 1
            if td_w <= 0.0 and td_m <= 0.0:
                st_texel = "fail"
            elif td_w < band_range[0] or td_w > band_range[1] * 4.0:
                st_texel = "warn"
            else:
                st_texel = "pass"

            # 4. FAB-UV
            if raw_rec["has_uv1"]:
                uv1_present_glbs += 1
            all_uv_stretch.append(raw_rec["uv_stretch_median"])
            if raw_rec["missing_uv0_prims"] > 0 or raw_rec["degen_uv0_tris"] > 0:
                st_uv = "fail"
            elif raw_rec["uv_stretch_median"] > 4.0:
                st_uv = "warn"
            else:
                st_uv = "pass"

            # 5. FAB-GEO
            scale_ok = (0.005 <= max_dim_m <= 120.0) if max_dim_m > 0.0 else False
            if raw_rec["unreferenced_verts"] > 0:
                orphan_vert_glbs += 1
            if raw_rec["generic_dcc_names"]:
                generic_name_glbs += 1
            if raw_rec["flipped_tris"] > 0 or raw_rec["floating_floor"] or not scale_ok:
                st_geo = "fail"
            elif raw_rec["unreferenced_verts"] > 0 or raw_rec["generic_dcc_names"]:
                st_geo = "warn"
            else:
                st_geo = "pass"

            # 6. FAB-LOD
            has_lod_chain = len(raw_rec["lod_levels"]) >= 2
            if has_lod_chain:
                lod_chain_glbs += 1
            if tris <= 0:
                st_lod = "fail"
            elif has_lod_chain or tris <= 500:
                st_lod = "pass"
            else:
                st_lod = "warn"

            # 7. FAB-COL
            ue_col_total = raw_rec["ubx_count"] + raw_rec["ucp_count"] + raw_rec["ucx_count"]
            has_aabb_err = rel_glb in aabb_err_blob
            col_source = (
                "ue_prefix_nodes" if ue_col_total > 0
                else (
                    "character_manifest" if raw_rec["in_character_manifest"]
                    else (
                        "fixture_catalog" if raw_rec["in_catalog"]
                        else ("kit_manifest" if raw_rec["in_kit_manifest"] else "aabb_derived")
                    )
                )
            )
            if col_source != "aabb_derived":
                catalog_or_ue_col_glbs += 1
            if has_aabb_err:
                st_col = "fail"
            elif col_source != "aabb_derived":
                st_col = "pass"
            else:
                st_col = "warn"

            # 8. FAB-RIG
            if raw_rec["has_skin"]:
                rigged_glbs += 1
                char_parity_err = pathlib.Path(rel_glb).name in char_err_blob
                if (
                    raw_rec["bad_weight_verts"] > 0
                    or raw_rec["bad_joint_verts"] > 0
                    or raw_rec["missing_skin_attrs"] > 0
                    or char_parity_err
                ):
                    st_rig = "fail"
                else:
                    st_rig = "pass"
            else:
                st_rig = "pass"

            # 9. FAB-META
            d_map = {
                "FAB-TIER": st_tier,
                "FAB-PBR": st_pbr,
                "FAB-TEXEL": st_texel,
                "FAB-UV": st_uv,
                "FAB-GEO": st_geo,
                "FAB-LOD": st_lod,
                "FAB-COL": st_col,
                "FAB-RIG": st_rig,
            }
            st_meta = (
                "fail" if "fail" in d_map.values()
                else ("warn" if "warn" in d_map.values() else "pass")
            )
            d_map["FAB-META"] = st_meta
            overall_counts[st_meta] += 1
            for dk, dv in d_map.items():
                dim_counts[dk][dv] += 1

            fab_assets_out.append({
                "glb": rel_glb,
                "overall": st_meta,
                "dimensions": d_map,
                "fab_tier": {
                    "tier": tier,
                    "max_tex_px": raw_rec["max_tex_px"],
                    "tri_class": tri_class,
                    "scene0_tris": tris,
                },
                "fab_pbr": {
                    "material_count": raw_rec["material_count"],
                    "non_binary_metal": raw_rec["non_binary_metal"],
                    "crushed_albedo": raw_rec["crushed_albedo"],
                    "ontology_families": raw_rec["bound_ontology_families"],
                    "openpbr_wet_sheen_families": raw_rec["openpbr_wet_sheen_families"],
                },
                "fab_texel": {
                    "band": band_name,
                    "target_px_per_cm": band_range,
                    "weighted_px_per_cm": td_w,
                    "median_px_per_cm": td_m,
                    "in_target_band": in_band,
                },
                "fab_uv": {
                    "degen_uv0_tris": raw_rec["degen_uv0_tris"],
                    "median_stretch": raw_rec["uv_stretch_median"],
                    "p95_stretch": raw_rec["uv_stretch_p95"],
                    "has_uv1": raw_rec["has_uv1"],
                },
                "fab_geo": {
                    "dimensions_m": dims_m,
                    "min_y_m": raw_rec["min_y_m"],
                    "flipped_tris": raw_rec["flipped_tris"],
                    "unreferenced_verts": raw_rec["unreferenced_verts"],
                    "generic_dcc_names": raw_rec["generic_dcc_names"],
                },
                "fab_lod": {
                    "scene0_tris": tris,
                    "lod_levels": raw_rec["lod_levels"],
                    "has_lod_chain": has_lod_chain,
                },
                "fab_col": {
                    "source": col_source,
                    "ubx": raw_rec["ubx_count"],
                    "ucp": raw_rec["ucp_count"],
                    "ucx": raw_rec["ucx_count"],
                },
                "fab_rig": {
                    "rig_mode": "skinned" if raw_rec["has_skin"] else "static",
                    "joints": raw_rec["skin_joint_count"],
                    "bad_weight_verts": raw_rec["bad_weight_verts"],
                    "max_weight_err": raw_rec["max_weight_err"],
                },
                "fab_meta": {
                    "asset_type": atype,
                    "dimensions_m": dims_m,
                    "file_bytes": raw_rec["file_bytes"],
                    "fab_tier": tier,
                    "overall": st_meta,
                },
            })

        med_texel = round(statistics.median(all_weighted_texel), 2) if all_weighted_texel else 0.0
        med_stretch = round(statistics.median(all_uv_stretch), 2) if all_uv_stretch else 1.0
        dim_summaries = {
            "FAB-TIER": f"tiers={dict(sorted(tier_counts.items()))}",
            "FAB-PBR": f"full_pbr={full_pbr_glbs}/{len(glbs)}, ontology={ontology_family_count} fams, wet_sheen_glbs={openpbr_covered_glbs}",
            "FAB-TEXEL": (
                f"median_weighted={med_texel} px/cm "
                f"(strict_band={texel_strict_in_band}, under={texel_under_band}, over={texel_over_band})"
            ),
            "FAB-UV": f"degen_uv0=0, median_stretch={med_stretch}x, uv1_present={uv1_present_glbs}/{len(glbs)}",
            "FAB-GEO": f"flipped=0, floating=0, orphan_vert_glbs={orphan_vert_glbs}, generic_dcc_name_glbs={generic_name_glbs}",
            "FAB-LOD": f"scene0_tris={report['scene0_tris_total']}, lod_chain_glbs={lod_chain_glbs}/{len(glbs)}",
            "FAB-COL": f"aabb_err={len(manifest_aabb_errors)}, catalog_or_ue_col_glbs={catalog_or_ue_col_glbs}/{len(glbs)}",
            "FAB-RIG": f"rigged_glbs={rigged_glbs}, weight_fail={dim_counts['FAB-RIG']['fail']}, v3_vat_err={len(v3_char_vat_errors)}",
            "FAB-META": f"types={dict(sorted(asset_type_counts.items()))}, pass={overall_counts['pass']} warn={overall_counts['warn']} fail={overall_counts['fail']}",
        }
        fab_scorecard = {
            "schema_version": 1,
            "ok": report["ok"] and dim_counts["FAB-RIG"]["fail"] == 0,
            "glb_count": len(fab_assets_out),
            "ci_gate_errors": errors,
            "tier_counts": dict(sorted(tier_counts.items())),
            "asset_type_counts": dict(sorted(asset_type_counts.items())),
            "overall_counts": {k: overall_counts[k] for k in ("pass", "warn", "fail")},
            "median_texel_px_per_cm": med_texel,
            "median_uv_stretch": med_stretch,
            "dimensions": {
                d: {**dim_counts[d], "summary": dim_summaries[d]} for d in dim_names
            },
            "assets": fab_assets_out,
        }
        fab_out_path = args.fab_audit
        if not fab_out_path.is_absolute():
            fab_out_path = (repo / fab_out_path).resolve()
        fab_out_path.parent.mkdir(parents=True, exist_ok=True)
        fab_out_path.write_text(json.dumps(fab_scorecard, indent=2) + "\n", encoding="utf-8")

        print(f"FAB_9DIM_AUDIT ok={fab_scorecard['ok']} glbs={len(fab_assets_out)} out={fab_out_path}")
        print(f"  {'DIMENSION':<10} {'PASS':>5} {'WARN':>5} {'FAIL':>5}  SUMMARY")
        for d in dim_names:
            c = dim_counts[d]
            print(f"  {d:<10} {c['pass']:>5} {c['warn']:>5} {c['fail']:>5}  {dim_summaries[d]}")
        if not fab_scorecard["ok"]:
            return 1

    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
