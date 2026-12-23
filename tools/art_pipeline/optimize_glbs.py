"""Self-contained 567-GLB optimizer & shared procedural PBR trim library builder.

Zero external gltfpack / blender / ktx dependency: uses PIL/numpy + crates/art_baker.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

import numpy as np
from PIL import Image

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from build_ground_soils import linear_to_srgb, srgb_to_linear
from check_fixture_catalog import audit_all_glbs, check_catalog
from common.proc_guard import run_bounded
from ktx2_io import batch_encode_raw_mips, ensure_art_baker

SHARED_SIZE = 256


def _value_noise(rng: np.random.Generator, size: int, waves: int) -> np.ndarray:
    grid = rng.random((waves, waves), dtype=np.float32)
    loc = (np.arange(size, dtype=np.float32) + 0.5) * (waves / size)
    c0 = np.floor(loc).astype(np.int32)
    t = loc - c0
    w = (t * t * t * (10.0 + t * (-15.0 + 6.0 * t))).astype(np.float32)
    c1 = (c0 + 1) % waves
    row = grid[:, c0] * (1.0 - w) + grid[:, c1] * w
    return row[c0, :] * (1.0 - w[:, None]) + row[c1, :] * w[:, None]


def _halve_periodic(arr: np.ndarray) -> np.ndarray:
    across = (
        np.roll(arr, 1, axis=1)
        + 3.0 * arr
        + 3.0 * np.roll(arr, -1, axis=1)
        + np.roll(arr, -2, axis=1)
    )[:, ::2] * 0.125
    return (
        np.roll(across, 1, axis=0)
        + 3.0 * across
        + 3.0 * np.roll(across, -1, axis=0)
        + np.roll(across, -2, axis=0)
    )[::2] * 0.125


def _bake_shared_pbr_mips(
    rgb: np.ndarray,
    height: np.ndarray,
    roughness: np.ndarray,
    ao: np.ndarray,
    metal: float,
    period_m: float,
) -> dict[str, list[np.ndarray]]:
    size = rgb.shape[0]
    lin_rgb = srgb_to_linear(np.clip(rgb, 0.0, 1.0))
    ao = np.clip(ao, 0.45, 1.0).astype(np.float32)
    r_cur = np.clip(roughness, 0.015, 0.99).astype(np.float32)
    m_cur = np.full((size, size), metal, dtype=np.float32)

    grad_scale = size / (2.0 * period_m)
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * grad_scale
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * grad_scale
    n_cur = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
    n_cur /= np.linalg.norm(n_cur, axis=2, keepdims=True)

    levels: dict[str, list[np.ndarray]] = {"Diffuse": [], "nor_gl": [], "arm": []}
    while True:
        n_len = np.clip(np.linalg.norm(n_cur, axis=2), 1e-4, 1.0)
        n_unit = n_cur / n_len[..., None]
        toksvig = np.clip((1.0 - n_len) / (2.0 * np.maximum(n_len, 0.25)), 0.0, 0.5)
        r_mip = np.sqrt(np.clip(r_cur * r_cur + toksvig, 0.000225, 1.0))

        d_u8 = np.rint(
            np.clip(np.concatenate((linear_to_srgb(lin_rgb), np.ones((*ao.shape, 1), dtype=np.float32)), axis=2), 0.0, 1.0)
            * 255.0
        ).astype(np.uint8)
        n_u8 = np.rint(
            np.clip(np.concatenate((n_unit * 0.5 + 0.5, np.ones((*ao.shape, 1), dtype=np.float32)), axis=2), 0.0, 1.0)
            * 255.0
        ).astype(np.uint8)
        a_u8 = np.rint(
            np.clip(np.stack((ao, r_mip, m_cur, np.ones_like(ao)), axis=2), 0.0, 1.0) * 255.0
        ).astype(np.uint8)

        levels["Diffuse"].append(d_u8)
        levels["nor_gl"].append(n_u8)
        levels["arm"].append(a_u8)

        if lin_rgb.shape[0] == 1:
            return levels
        lin_rgb = _halve_periodic(lin_rgb)
        ao = _halve_periodic(ao)
        m_cur = _halve_periodic(m_cur)
        n_cur = (
            n_cur[0::2, 0::2] + n_cur[0::2, 1::2] + n_cur[1::2, 0::2] + n_cur[1::2, 1::2]
        ) * 0.25
        r_var = r_cur * r_cur
        r_cur = np.sqrt(
            (r_var[0::2, 0::2] + r_var[0::2, 1::2] + r_var[1::2, 0::2] + r_var[1::2, 1::2]) * 0.25
        )


def _gen_shared_family(family: str, seed: int) -> tuple[dict[str, list[np.ndarray]], float]:
    rng = np.random.default_rng(seed)
    n1 = _value_noise(rng, SHARED_SIZE, 11)
    n2 = _value_noise(rng, SHARED_SIZE, 37)
    n3 = _value_noise(rng, SHARED_SIZE, 97)
    y, x = np.mgrid[0:SHARED_SIZE, 0:SHARED_SIZE].astype(np.float32) / SHARED_SIZE

    if family in ("bare-steel", "brushed-aluminum", "copper", "brass"):
        streak = 0.5 * _value_noise(rng, SHARED_SIZE, 7) + 0.5 * _value_noise(rng, SHARED_SIZE, 113)
        brush = sum(np.roll(streak, k, axis=1) for k in range(5)) * 0.2
        grain = 0.65 * brush + 0.35 * n3
        base_r = {"bare-steel": 0.42, "brushed-aluminum": 0.30, "copper": 0.38, "brass": 0.34}[family]
        rough = base_r + (grain - 0.5) * 0.14
        height = 0.0005 * grain
        ao = 0.92 + 0.08 * grain
        # Calibrated neutral-bright diffuse so GLB baseColorFactor preserves original alloy tint
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.92, dtype=np.float32) + (grain - 0.5)[..., None] * 0.08
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 1.0, 0.5), 1.0

    if family == "painted-metal":
        # Painted / powder-coated metal is a dielectric topcoat (metallic = 0.0).
        pebble = 0.55 * n2 + 0.45 * n3
        height = 0.00035 * pebble + 0.00018 * n1
        rough = 0.46 + (pebble - 0.5) * 0.12 + (n1 - 0.5) * 0.06
        ao = 0.94 + 0.06 * pebble
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.94, dtype=np.float32) + (pebble - 0.5)[..., None] * 0.05
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.6), 0.0

    if family == "clear-glass":
        # Architectural / vehicle float glass: ultra-smooth dielectric R in [0.04, 0.08], M = 0.0.
        ripple = 0.65 * n1 + 0.35 * n2
        height = 0.00003 * ripple
        rough = 0.06 + (ripple - 0.5) * 0.03
        ao = 0.97 + 0.03 * ripple
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.96, dtype=np.float32) + (ripple - 0.5)[..., None] * 0.02
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.8), 0.0

    if family == "mirror-glass":
        # Silvered specular mirror: near-zero roughness R ~ 0.02, conductor M = 0.95.
        micro = 0.7 * n1 + 0.3 * n2
        height = 0.00001 * micro
        rough = 0.020 + (micro - 0.5) * 0.006
        ao = 0.98 + 0.02 * micro
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.96, dtype=np.float32) + (micro - 0.5)[..., None] * 0.015
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.95, 0.8), 0.95

    if family == "emissive-optic":
        # Headlamps, marker lenses, LED panels, backlit CRTs/LCDs: crisp optical dielectric R ~ 0.12.
        flute = 0.5 + 0.5 * np.sin(2.0 * np.pi * x * 16.0)
        optic = 0.55 * n2 + 0.30 * flute + 0.15 * n3
        height = 0.00012 * optic
        rough = 0.12 + (optic - 0.5) * 0.06
        ao = 0.96 + 0.04 * optic
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.96, dtype=np.float32) + (optic - 0.5)[..., None] * 0.03
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.4), 0.0

    if family == "matte-polymer":
        # Moulded ABS/polymer housings, dashboards, shrouds, grilles, chassis trim: dielectric R ~ 0.62.
        stipple = 0.45 * n2 + 0.55 * n3
        height = 0.00040 * stipple + 0.00012 * n1
        rough = 0.62 + (stipple - 0.5) * 0.10
        ao = 0.92 + 0.08 * stipple
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.93, dtype=np.float32) + (stipple - 0.5)[..., None] * 0.06
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.45), 0.0

    if family == "foliage-matte":
        # Botanical leaves, needles, moss, organic produce: dielectric matte-satin R ~ 0.74.
        vein = 0.5 + 0.5 * np.sin(2.0 * np.pi * (x * 6.0 + y * 4.0 + 0.35 * n1))
        cell = 0.55 * vein + 0.45 * n3
        height = 0.00085 * cell
        rough = 0.74 + (0.5 - cell) * 0.12
        ao = 0.86 + 0.14 * cell
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.92, dtype=np.float32) + (cell - 0.5)[..., None] * 0.10
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.35), 0.0

    if family == "soil-loam":
        # Potting soil, mulch, organic loam, akadama grit: matte granular dielectric R ~ 0.92.
        clod = 0.35 * n1 + 0.35 * n2 + 0.30 * n3
        height = 0.0026 * clod
        rough = 0.92 + (0.5 - clod) * 0.08
        ao = 0.78 + 0.22 * clod
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.88, dtype=np.float32) + (clod - 0.5)[..., None] * 0.16
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.6), 0.0

    if family == "ceramic-glaze":
        # Fired stoneware, earthenware, porcelain enamel & tableware glaze: smooth dielectric R ~ 0.18.
        glaze = 0.55 * n1 + 0.30 * n2 + 0.15 * n3
        height = 0.00016 * glaze
        rough = 0.18 + (glaze - 0.5) * 0.06
        ao = 0.95 + 0.05 * glaze
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.95, dtype=np.float32) + (glaze - 0.5)[..., None] * 0.04
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.5), 0.0

    if family in ("aged-wood", "oak-timber"):
        ring = 0.5 + 0.5 * np.sin(2.0 * np.pi * (x * 9.0 + 0.35 * n1 + 0.08 * n2))
        fibre = _value_noise(rng, SHARED_SIZE, 127)
        grain = 0.65 * ring + 0.35 * fibre
        height = 0.0014 * grain
        rough = (0.78 if family == "aged-wood" else 0.64) + (0.5 - grain) * 0.14
        ao = 0.84 + 0.16 * grain
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.90, dtype=np.float32) + (grain - 0.5)[..., None] * 0.14
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.8), 0.0

    if family in ("concrete", "plaster"):
        speck = 0.5 * n1 + 0.3 * n2 + 0.2 * n3
        height = 0.0022 * speck
        rough = (0.86 if family == "concrete" else 0.78) + (0.5 - speck) * 0.10
        ao = 0.82 + 0.18 * speck
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.91, dtype=np.float32) + (speck - 0.5)[..., None] * 0.10
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 1.0), 0.0

    if family == "brick":
        course = (y * 6.0) % 1.0
        row_id = np.floor(y * 6.0)
        joint_x = ((x * 3.0 + 0.5 * (row_id % 2.0)) % 1.0)
        mortar = (course < 0.12) | (joint_x < 0.06)
        height = np.where(mortar, 0.0, 0.003 + 0.0012 * n3)
        rough = np.where(mortar, 0.92, 0.80 + 0.08 * (n2 - 0.5))
        ao = np.where(mortar, 0.72, 0.90 + 0.10 * n3)
        rgb = np.where(
            mortar[..., None],
            np.array([0.76, 0.74, 0.72], dtype=np.float32),
            np.array([0.94, 0.92, 0.90], dtype=np.float32) + (n3 - 0.5)[..., None] * 0.08,
        )
        return _bake_shared_pbr_mips(rgb.astype(np.float32), height.astype(np.float32), rough.astype(np.float32), ao.astype(np.float32), 0.0, 1.0), 0.0

    if family == "linen-fabric":
        warp = np.abs(np.sin(np.pi * x * 64.0 + 0.15 * n1))
        weft = np.abs(np.sin(np.pi * y * 64.0 + 0.15 * n2))
        weave = 0.5 * (warp + weft)
        slub = 0.65 * weave + 0.35 * n3
        height = 0.00065 * slub + 0.00025 * n1
        rough = 0.89 + (0.5 - slub) * 0.08
        ao = 0.86 + 0.14 * slub
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.91, dtype=np.float32) + (slub - 0.5)[..., None] * 0.16
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.35), 0.0

    if family in ("rubber", "leather"):
        grain = 0.55 * n2 + 0.45 * n3
        height = 0.0008 * grain
        rough = (0.88 if family == "rubber" else 0.58) + (0.5 - grain) * 0.14
        ao = 0.86 + 0.14 * grain
        rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.92, dtype=np.float32) + (grain - 0.5)[..., None] * 0.09
        return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.4), 0.0

    # porcelain / ceramic
    glaze = 0.6 * n1 + 0.4 * n2
    height = 0.00015 * glaze
    rough = 0.20 + (glaze - 0.5) * 0.06
    ao = 0.96 + 0.04 * glaze
    rgb = np.full((SHARED_SIZE, SHARED_SIZE, 3), 0.96, dtype=np.float32) + (glaze - 0.5)[..., None] * 0.03
    return _bake_shared_pbr_mips(rgb, height, rough, ao, 0.0, 0.5), 0.0


SHARED_FAMILIES = (
    "painted-metal",
    "bare-steel",
    "brushed-aluminum",
    "copper",
    "brass",
    "aged-wood",
    "oak-timber",
    "concrete",
    "brick",
    "linen-fabric",
    "rubber",
    "porcelain",
    "leather",
    "plaster",
    "clear-glass",
    "mirror-glass",
    "emissive-optic",
    "matte-polymer",
    "foliage-matte",
    "soil-loam",
    "ceramic-glaze",
)

# Word-boundary-safe semantic rules (order matters: specific non-metallic ceramics/glass/foliage/soil
# before bare alloys so "ironstone", "iron red stoneware", "low-iron glass", "porcelain enamel",
# and "endgrain lipping" never collide with metal families).
NAME_RULES = [
    ("mirror", "mirror-glass"),
    ("silvered", "mirror-glass"),
    ("windscreen", "clear-glass"),
    ("windshield", "clear-glass"),
    ("glazing", "clear-glass"),
    ("skylight", "clear-glass"),
    ("glass", "clear-glass"),
    ("headlamp", "emissive-optic"),
    ("taillamp", "emissive-optic"),
    ("beacon", "emissive-optic"),
    ("phosphor", "emissive-optic"),
    ("mfd_screen", "emissive-optic"),
    ("diffuser", "emissive-optic"),
    ("stoneware", "ceramic-glaze"),
    ("earthenware", "ceramic-glaze"),
    ("ironstone", "ceramic-glaze"),
    ("porcelain", "ceramic-glaze"),
    ("ceramic", "ceramic-glaze"),
    ("glaze", "ceramic-glaze"),
    ("basin", "ceramic-glaze"),
    ("toilet", "ceramic-glaze"),
    ("sink", "ceramic-glaze"),
    ("foliage", "foliage-matte"),
    ("leaves", "foliage-matte"),
    ("leaf", "foliage-matte"),
    ("needle", "foliage-matte"),
    ("moss", "foliage-matte"),
    ("cactus", "foliage-matte"),
    ("soil", "soil-loam"),
    ("loam", "soil-loam"),
    ("akadama", "soil-loam"),
    ("mulch", "soil-loam"),
    ("grit", "soil-loam"),
    ("brass", "brass"),
    ("bronze", "brass"),
    ("copper", "copper"),
    ("chrome", "brushed-aluminum"),
    ("aluminum", "brushed-aluminum"),
    ("aluminium", "brushed-aluminum"),
    ("stainless", "brushed-aluminum"),
    ("galvaniz", "bare-steel"),
    ("steel", "bare-steel"),
    ("cast_iron", "bare-steel"),
    ("wrought_iron", "bare-steel"),
    ("forged_iron", "bare-steel"),
    ("zinc", "bare-steel"),
    ("bolt", "bare-steel"),
    ("hinge", "bare-steel"),
    ("rail", "bare-steel"),
    ("chassis_dark", "matte-polymer"),
    ("hvac_shroud", "matte-polymer"),
    ("vent_grille", "matte-polymer"),
    ("dashboard", "matte-polymer"),
    ("polymer", "matte-polymer"),
    ("plastic", "matte-polymer"),
    ("powder", "painted-metal"),
    ("paint", "painted-metal"),
    ("lacquer", "painted-metal"),
    ("enamel", "painted-metal"),
    ("oak", "oak-timber"),
    ("maple", "oak-timber"),
    ("birch", "oak-timber"),
    ("pine", "oak-timber"),
    ("lipping", "oak-timber"),
    ("wood", "aged-wood"),
    ("timber", "aged-wood"),
    ("plank", "aged-wood"),
    ("walnut", "aged-wood"),
    ("teak", "aged-wood"),
    ("slat", "aged-wood"),
    ("crate", "aged-wood"),
    ("brick", "brick"),
    ("masonry", "brick"),
    ("concrete", "concrete"),
    ("stone", "concrete"),
    ("cement", "concrete"),
    ("granite", "concrete"),
    ("kerb", "concrete"),
    ("plaster", "plaster"),
    ("stucco", "plaster"),
    ("gypsum", "plaster"),
    ("terracotta", "plaster"),
    ("rubber", "rubber"),
    ("tyre", "rubber"),
    ("tire", "rubber"),
    ("gasket", "rubber"),
    ("leather", "leather"),
    ("vinyl", "leather"),
    ("paper", "matte-print"),
    ("label", "matte-print"),
    ("poster", "matte-print"),
    ("print", "matte-print"),
    ("upholster", "linen-fabric"),
    ("fabric", "linen-fabric"),
    ("cloth", "linen-fabric"),
    ("linen", "linen-fabric"),
    ("cotton", "linen-fabric"),
    ("cushion", "linen-fabric"),
    ("carpet", "linen-fabric"),
    ("mattress", "linen-fabric"),
]


def _build_shared_pbr(shared_dir: Path) -> dict[str, dict]:
    shared_dir.mkdir(parents=True, exist_ok=True)
    jobs: list[dict] = []
    specs: dict[str, dict] = {}
    for idx, fam in enumerate(SHARED_FAMILIES):
        levels, metal = _gen_shared_family(fam, 5000 + idx)
        for ch, fmt, alpha in (("Diffuse", "bc7-srgb", True), ("nor_gl", "bc5-unorm", False), ("arm", "bc7-unorm", False)):
            jobs.append({
                "format": fmt,
                "levels": levels[ch],
                "output": shared_dir / f"{fam}-{ch}.ktx2",
                "preserve_alpha": alpha,
                "fast": True,
                "writer": "Survival Lab shared PBR library",
            })
        specs[fam] = {
            "diffuse_uri": f"../shared_pbr/{fam}-Diffuse.ktx2",
            "normal_uri": f"../shared_pbr/{fam}-nor_gl.ktx2",
            "arm_uri": f"../shared_pbr/{fam}-arm.ktx2",
            "metallic_factor": metal,
            "normal_scale": 0.70,
            "occlusion_strength": 0.70,
        }
    batch_encode_raw_mips(jobs, zstd_level=9)
    print(f"[glb_opt] built {len(SHARED_FAMILIES)} shared_pbr KTX2 material families -> {shared_dir}")
    return specs


def _rgba_mips(arr: np.ndarray, is_srgb: bool) -> list[np.ndarray]:
    f = arr.astype(np.float32) / 255.0
    rgb = srgb_to_linear(f[..., :3]) if is_srgb else f[..., :3]
    alpha = f[..., 3]
    levels: list[np.ndarray] = []
    while True:
        out_rgb = linear_to_srgb(rgb) if is_srgb else rgb
        merged = np.concatenate((out_rgb, alpha[..., None]), axis=2)
        levels.append(np.rint(np.clip(merged, 0.0, 1.0) * 255.0).astype(np.uint8))
        h, w = rgb.shape[:2]
        if h == 1 and w == 1:
            return levels
        if h >= 2 and w >= 2:
            rgb = _halve_periodic(rgb)
            alpha = _halve_periodic(alpha)
        else:
            nh, nw = max(1, h // 2), max(1, w // 2)
            rgb = rgb[:nh * 2, :nw * 2].reshape(nh, 1 if h == 1 else 2, nw, 1 if w == 1 else 2, 3).mean(axis=(1, 3))
            alpha = alpha[:nh * 2, :nw * 2].reshape(nh, 1 if h == 1 else 2, nw, 1 if w == 1 else 2).mean(axis=(1, 3))


def _dedup_and_encode_embedded_images(models_dir: Path, shared_dir: Path) -> dict[str, str]:
    baker = ensure_art_baker()
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        ext_dir = tmp_dir / "extracted"
        manifest_out = tmp_dir / "extracted_manifest.json"
        run_bounded(
            [
                str(baker),
                "extract-glb-images",
                "--models-dir",
                str(models_dir),
                "--out-dir",
                str(ext_dir),
                "--manifest-out",
                str(manifest_out),
            ],
            timeout_s=120.0,
            check=True,
        )
        extracted = json.loads(manifest_out.read_text(encoding="utf-8"))
        if not extracted:
            return {}

        # Scan GLB material slot bindings by exact embedded image sha256 so we know
        # which extracted hash_hex is normalTexture vs metallicRoughness/occlusion (linear) vs sRGB Diffuse.
        import hashlib
        import struct

        sha256_to_hash_hex: dict[str, str] = {}
        for hash_hex, info in extracted.items():
            img_bytes = Path(info["file"]).read_bytes()
            sha256_to_hash_hex[hashlib.sha256(img_bytes).hexdigest()] = hash_hex

        normal_hashes: set[str] = set()
        linear_hashes: set[str] = set()
        srgb_hashes: set[str] = set()
        for glb_path in sorted(models_dir.glob("*.glb")):
            raw = glb_path.read_bytes()
            if len(raw) < 20:
                continue
            js_len, = struct.unpack_from("<I", raw, 12)
            doc = json.loads(raw[20:20 + js_len])
            bstart = 20 + js_len
            bin_slice = raw[bstart + 8 :] if bstart + 8 <= len(raw) else b""
            bvs = doc.get("bufferViews", [])
            imgs = doc.get("images", [])
            texs = doc.get("textures", [])

            def _resolve_tex_hash(tex_info: dict | None) -> str | None:
                if not isinstance(tex_info, dict) or "index" not in tex_info:
                    return None
                ti = tex_info["index"]
                if not (0 <= ti < len(texs)):
                    return None
                si = texs[ti].get("source")
                if si is None or not (0 <= si < len(imgs)):
                    return None
                bv_idx = imgs[si].get("bufferView")
                if bv_idx is None or not (0 <= bv_idx < len(bvs)):
                    return None
                bv = bvs[bv_idx]
                off = int(bv.get("byteOffset", 0))
                length = int(bv.get("byteLength", 0))
                if off + length > len(bin_slice) or length <= 0:
                    return None
                return sha256_to_hash_hex.get(hashlib.sha256(bin_slice[off : off + length]).hexdigest())

            for mat in doc.get("materials", []):
                pbr = mat.get("pbrMetallicRoughness", {})
                if h := _resolve_tex_hash(pbr.get("baseColorTexture")):
                    srgb_hashes.add(h)
                if h := _resolve_tex_hash(mat.get("emissiveTexture")):
                    srgb_hashes.add(h)
                if h := _resolve_tex_hash(mat.get("normalTexture")):
                    normal_hashes.add(h)
                for lin_info in (pbr.get("metallicRoughnessTexture"), mat.get("occlusionTexture")):
                    if h := _resolve_tex_hash(lin_info):
                        linear_hashes.add(h)

        # Encode using authoritative GLB slot bindings first, falling back to content heuristic only if unbound
        jobs: list[dict] = []
        uri_map: dict[str, str] = {}
        for hash_hex, info in sorted(extracted.items()):
            img_path = Path(info["file"])
            short = hash_hex[:12]
            with Image.open(img_path) as im:
                arr = np.asarray(im.convert("RGBA"), dtype=np.uint8)
            # Round dimensions to power-of-two if non-POT for clean mipmaps
            h, w = arr.shape[:2]
            pw = 1 << max(2, (w - 1).bit_length())
            ph = 1 << max(2, (h - 1).bit_length())
            pw = min(pw, 1024)
            ph = min(ph, 1024)
            if (w, h) != (pw, ph):
                arr = np.asarray(
                    Image.fromarray(arr).resize((pw, ph), Image.Resampling.LANCZOS),
                    dtype=np.uint8,
                )

            # Slot-driven format selection (never encode embedded ARM/occlusion maps as bc7-srgb!)
            is_normal_heuristic = (
                float(np.median(arr[..., 2])) > 215.0
                and abs(float(arr[..., 0].mean()) - 127.5) < 18.0
                and abs(float(arr[..., 1].mean()) - 127.5) < 18.0
                and float(arr[..., 2].min()) > 100.0
                and float(arr[..., 3].min()) == 255.0
            )
            if hash_hex in normal_hashes or (hash_hex not in srgb_hashes and hash_hex not in linear_hashes and is_normal_heuristic):
                fmt = "bc5-unorm"
                mips = _rgba_mips(arr, is_srgb=False)
                out_name = f"emb_{short}-nor_gl.ktx2"
                preserve_alpha = False
            elif hash_hex in linear_hashes and hash_hex not in srgb_hashes:
                fmt = "bc7-unorm"
                mips = _rgba_mips(arr, is_srgb=False)
                out_name = f"emb_{short}-arm.ktx2"
                preserve_alpha = False
            else:
                fmt = "bc7-srgb"
                mips = _rgba_mips(arr, is_srgb=True)
                out_name = f"emb_{short}.ktx2"
                preserve_alpha = True

            jobs.append({
                "format": fmt,
                "levels": mips,
                "output": shared_dir / out_name,
                "preserve_alpha": preserve_alpha,
                "fast": True,
                "writer": "Survival Lab deduplicated GLB texture",
            })
            uri_map[hash_hex] = f"../shared_pbr/{out_name}"

        batch_encode_raw_mips(jobs, zstd_level=9)
        print(f"[glb_opt] deduplicated {len(uri_map)} unique embedded images -> mipmapped BC7/BC5 KTX2")
        return uri_map


def optimize_all_glbs(assets_dir: Path) -> None:
    models_dir = assets_dir / "kits/models"
    shared_dir = assets_dir / "kits/shared_pbr"
    catalog_path = assets_dir / "kits/fixture_catalog.json"

    shared_specs = _build_shared_pbr(shared_dir)
    uri_map = _dedup_and_encode_embedded_images(models_dir, shared_dir)

    catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    strict_budgets: dict[str, int] = {}
    for fam in catalog.get("families", {}).values():
        for tier in fam.get("tiers", {}).values():
            strict_budgets[Path(tier["model"]).name] = int(tier["max_triangles"])

    glbs = sorted(str(p) for p in models_dir.glob("*.glb"))
    manifest_payload = {
        "config": {
            "embedded_uri_map": uri_map,
            "shared_pbr": shared_specs,
            "name_rules": NAME_RULES,
            "default_family": "painted-metal",
            "catalog_strict_glbs": strict_budgets,
        },
        "glbs": glbs,
    }
    baker = ensure_art_baker()
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        manifest_path = tmp_dir / "glb_opt_manifest.json"
        report_path = tmp_dir / "glb_opt_report.json"
        manifest_path.write_text(json.dumps(manifest_payload), encoding="utf-8")
        run_bounded(
            [
                str(baker),
                "optimize-glb-batch",
                "--manifest",
                str(manifest_path),
                "--report-out",
                str(report_path),
            ],
            timeout_s=300.0,
            check=True,
        )

    cat_report = check_catalog(assets_dir, catalog)
    glb_report = audit_all_glbs(assets_dir, strict_p2=True)
    print(
        f"[verify] catalog_passed={cat_report['passed']} | "
        f"glbs={glb_report['glbs_checked']} valid={glb_report['valid_glbs']} "
        f"untextured={glb_report['untextured_materials']}/{glb_report['total_materials']} "
        f"({glb_report['untextured_ratio']*100:.1f}%) "
        f"high_ratio={glb_report['high_vertex_ratio_glbs']} "
        f"missing_tangents={glb_report['missing_tangent_glbs']} "
        f"double_rough={glb_report['double_roughness_materials']}"
    )
    if not cat_report["passed"]:
        raise RuntimeError(f"fixture_catalog failed: {cat_report['errors'][:5]}")
    if not glb_report["passed"]:
        raise RuntimeError(f"strict GLB audit failed: {glb_report['errors'][:10]}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assets", type=Path, default=REPO_ROOT / "assets")
    parser.add_argument(
        "--build-shared-only",
        action="store_true",
        help="Rebuild assets/kits/shared_pbr/ KTX2 material families without invoking art_baker optimize-glb-batch",
    )
    args = parser.parse_args()
    assets = args.assets.resolve()
    if args.build_shared_only:
        _build_shared_pbr(assets / "kits/shared_pbr")
        return 0
    optimize_all_glbs(assets)
    return 0


if __name__ == "__main__":
    sys.exit(main())
