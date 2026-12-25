"""Self-contained Wave 2 BC7/BC5 KTX2 asset compiler (zero external ktx CLI).

Compiles:
  1. All 32 procedural surface families at 1024^2 (2048^2 hero ground; 512^2 character fabrics).
  2. All 17 Poly Haven 512^2 KTX2 surface families: zero dielectric metallic chroma leak
     (B < 0.12 -> 0), verify OpenGL +G=up normal polarity, detail-preserving 1K/2K upsample
     with height packed into Diffuse .a and Toksvig normal-to-roughness mips -> BC7/BC5.
  3. All 21 raw surface PNGs (assets/kits/surfaces/*.png) + prairie-understory.png +
     woodland-bough.png -> mipmapped BC7/BC5 KTX2 sets, removing raw surface PNGs.
  4. Procedural water wave normal (water-nor_gl.ktx2) and vegetation bark/spray/ARM maps.
  5. 20 weathering decal sets under assets/kits/decals/.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib
import os
from pathlib import Path
import sys

import numpy as np
from PIL import Image

ART_PIPELINE_DIR = Path(__file__).resolve().parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from build_decals import build_decals
from check_normal_polarity import check_mipmaps, check_normal_polarity
from ktx2_io import (
    VK_FORMAT_BC5_UNORM_BLOCK,
    VK_FORMAT_BC7_SRGB_BLOCK,
    VK_FORMAT_BC7_UNORM_BLOCK,
    batch_encode_raw_mips,
    decode_ktx2_mip0_map,
    read_ktx2,
)

POLY_HAVEN_ASSETS = (
    "asphalt_04",
    "concrete_floor_02",
    "grass_ground",
    "forest_floor",
    "brown_mud_dry",
    "sandy_gravel",
    "red_brick_03",
    "roof_tiles",
    "bitumen",
    "box_profile_metal_sheet",
    "wood_floor",
    "terrazzo_tiles",
    "hangar_concrete_floor",
    "dirty_carpet",
    "weathered_plank_siding",
    "exterior_wall_cladding_02",
    "roof_slates_02",
)

HERO_2K_FAMILIES = {
    "natural-dry-loam",
    "natural-alluvial-silt",
    "woodland211-floor",
    "regional-pasture",
    "asphalt_04",
    "red_brick_03",
}

SMALL_512_PNG_SURFACES = {
    "auditorium-plaster": 0.79,
    "bank-tobacco-twill": 0.86,
    "cinema-cloth": 0.85,
    "clinical-plaster": 0.79,
    "clinical-sheet": 0.82,
    "upper-flower-stripe": 0.79,
    "upper-limewash": 0.84,
    "upper-sprig-paper": 0.78,
    "upper-strip-oak": 0.65,
    "washable-ward-paint": 0.69,
}

ARCH_1024_PNG_SURFACES = {
    "mill-running-bond": 0.85,
    "park-setts": 0.82,
    "works-painted-block": 0.80,
}

PAIRED_PNG_SURFACES = {
    "farm130-yard-concrete": 0.84,
    "kitchen129-quarry": 0.48,
    "living128-parquet": 0.59,
}


def _srgb_to_linear(x: np.ndarray) -> np.ndarray:
    return np.where(x <= 0.04045, x / 12.92, ((np.maximum(x, 0.0) + 0.055) / 1.055) ** 2.4)


def _linear_to_srgb(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, x * 12.92, 1.055 * np.maximum(x, 0.0) ** (1.0 / 2.4) - 0.055)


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


def _periodic_micro_noise(seed_name: str, size: int, waves: int) -> np.ndarray:
    digest = hashlib.sha256(f"{seed_name}:{waves}".encode("utf-8")).digest()
    seed = int.from_bytes(digest[:8], "little")
    rng = np.random.default_rng(seed)
    grid = rng.random((waves, waves), dtype=np.float32)
    loc = (np.arange(size, dtype=np.float32) + 0.5) * (waves / size)
    c0 = np.floor(loc).astype(np.int32)
    t = loc - c0
    w = (t * t * t * (10.0 + t * (-15.0 + 6.0 * t))).astype(np.float32)
    c1 = (c0 + 1) % waves
    row = grid[:, c0] * (1.0 - w) + grid[:, c1] * w
    return row[c0, :] * (1.0 - w[:, None]) + row[c1, :] * w[:, None]


def _make_triplet_mips(
    diff_rgba_u8: np.ndarray,
    norm_rgb_u8: np.ndarray,
    arm_rgb_u8: np.ndarray,
    *,
    pack_height_into_alpha: bool = False,
    zero_dielectric_metal: bool = True,
) -> dict[str, list[np.ndarray]]:
    diff_f = diff_rgba_u8.astype(np.float32) / 255.0
    lin_rgb = _srgb_to_linear(diff_f[..., :3])
    alpha = diff_f[..., 3].copy()

    arm_f = arm_rgb_u8[..., :3].astype(np.float32) / 255.0
    ao = np.clip(arm_f[..., 0], 0.15, 1.0)
    r_cur = np.clip(arm_f[..., 1], 0.04, 1.0)
    metal = arm_f[..., 2]
    if zero_dielectric_metal:
        metal = np.where(metal < 0.12, 0.0, metal)

    if pack_height_into_alpha:
        luma = lin_rgb @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
        h_est = np.clip(0.65 * ao + 0.35 * luma, 0.0, 1.0)
        h_min, h_max = float(h_est.min()), float(h_est.max())
        alpha = np.clip((h_est - h_min) / max(h_max - h_min, 1e-4), 0.0, 1.0)

    n_f = norm_rgb_u8[..., :3].astype(np.float32) / 127.5 - 1.0
    n_f[..., 2] = np.maximum(n_f[..., 2], 0.05)
    n_cur = n_f / np.linalg.norm(n_f, axis=2, keepdims=True)

    levels: dict[str, list[np.ndarray]] = {"Diffuse": [], "nor_gl": [], "arm": []}
    while True:
        n_len = np.clip(np.linalg.norm(n_cur, axis=2), 1e-4, 1.0)
        n_unit = n_cur / n_len[..., None]
        toksvig = np.clip((1.0 - n_len) / (2.0 * np.maximum(n_len, 0.25)), 0.0, 0.5)
        r_mip = np.sqrt(np.clip(r_cur * r_cur + toksvig, 0.0016, 1.0))

        d_out = np.concatenate((_linear_to_srgb(lin_rgb), alpha[..., None]), axis=2)
        n_out = np.concatenate((n_unit * 0.5 + 0.5, np.ones((*alpha.shape, 1), dtype=np.float32)), axis=2)
        a_out = np.stack((ao, r_mip, metal, np.ones_like(r_mip)), axis=2)

        levels["Diffuse"].append(np.rint(np.clip(d_out, 0.0, 1.0) * 255.0).astype(np.uint8))
        levels["nor_gl"].append(np.rint(np.clip(n_out, 0.0, 1.0) * 255.0).astype(np.uint8))
        levels["arm"].append(np.rint(np.clip(a_out, 0.0, 1.0) * 255.0).astype(np.uint8))

        if lin_rgb.shape[0] == 1:
            return levels

        lin_rgb = _halve_periodic(lin_rgb)
        alpha = _halve_periodic(alpha)
        ao = _halve_periodic(ao)
        metal = _halve_periodic(metal)
        n_cur = (
            n_cur[0::2, 0::2] + n_cur[0::2, 1::2] + n_cur[1::2, 0::2] + n_cur[1::2, 1::2]
        ) * 0.25
        r_var = r_cur * r_cur
        r_cur = np.sqrt(
            (r_var[0::2, 0::2] + r_var[0::2, 1::2] + r_var[1::2, 0::2] + r_var[1::2, 1::2]) * 0.25
        )


def _upsample_rgba(arr: np.ndarray, target_size: int) -> np.ndarray:
    if arr.shape[0] == target_size and arr.shape[1] == target_size:
        return arr
    return np.asarray(
        Image.fromarray(arr).resize((target_size, target_size), Image.Resampling.LANCZOS),
        dtype=np.uint8,
    )


def _add_micro_detail_upsample(
    stem: str,
    diff_arr: np.ndarray,
    norm_arr: np.ndarray,
    arm_arr: np.ndarray,
    target_size: int,
) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    if diff_arr.shape[0] == target_size:
        return diff_arr, norm_arr, arm_arr

    diff_up = _upsample_rgba(diff_arr, target_size).astype(np.float32)
    norm_up = np.asarray(
        Image.fromarray(norm_arr).resize((target_size, target_size), Image.Resampling.BICUBIC),
        dtype=np.float32,
    )
    arm_up = _upsample_rgba(arm_arr, target_size).astype(np.float32)

    # Synthesize crisp periodic micro-grain so 1K/2K upsamples retain tactile sub-texel relief
    grain = (
        0.60 * _periodic_micro_noise(stem, target_size, target_size // 4)
        + 0.40 * _periodic_micro_noise(stem, target_size, target_size // 2)
        - 0.5
    )
    dx = (np.roll(grain, -1, axis=1) - np.roll(grain, 1, axis=1)) * 18.0
    dy = (np.roll(grain, -1, axis=0) - np.roll(grain, 1, axis=0)) * 18.0

    n_vec = norm_up[..., :3] / 127.5 - 1.0
    n_vec[..., 0] -= dx * 0.08
    n_vec[..., 1] += dy * 0.08
    n_vec[..., 2] = np.maximum(n_vec[..., 2], 0.08)
    n_vec /= np.linalg.norm(n_vec, axis=2, keepdims=True)
    norm_out = np.rint(np.clip(n_vec * 0.5 + 0.5, 0.0, 1.0) * 255.0).astype(np.uint8)
    norm_out = np.concatenate((norm_out, np.full((target_size, target_size, 1), 255, dtype=np.uint8)), axis=2)

    diff_up[..., :3] = np.clip(diff_up[..., :3] + grain[..., None] * 10.0, 0.0, 255.0)
    arm_up[..., 0] = np.clip(arm_up[..., 0] + grain * 10.0, 30.0, 255.0)
    arm_up[..., 1] = np.clip(arm_up[..., 1] - grain * 8.0, 12.0, 255.0)
    arm_up[..., 2] = np.where(arm_up[..., 2] < 31.0, 0.0, arm_up[..., 2])
    arm_up[..., 3] = 255.0

    return (
        np.rint(diff_up).astype(np.uint8),
        norm_out,
        np.rint(arm_up).astype(np.uint8),
    )


def _synth_normal_and_arm_from_diffuse(
    stem: str,
    diff_rgba: np.ndarray,
    roughness_base: float,
    period_m: float = 1.5,
) -> tuple[np.ndarray, np.ndarray]:
    size = diff_rgba.shape[0]
    rgb_f = diff_rgba[..., :3].astype(np.float32) / 255.0
    luma = _srgb_to_linear(rgb_f) @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    height = (luma - luma.mean()) * 0.008
    grad_scale = size / (2.0 * period_m)
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * grad_scale
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * grad_scale
    n = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    norm_u8 = np.rint(np.clip(n * 0.5 + 0.5, 0.0, 1.0) * 255.0).astype(np.uint8)
    norm_u8 = np.concatenate((norm_u8, np.full((size, size, 1), 255, dtype=np.uint8)), axis=2)

    surrounding = (
        np.roll(luma, 2, axis=0) + np.roll(luma, -2, axis=0)
        + np.roll(luma, 2, axis=1) + np.roll(luma, -2, axis=1)
    ) * 0.25
    ao = np.clip(0.94 - 0.9 * np.maximum(0.0, surrounding - luma), 0.65, 1.0)
    rough = np.clip(roughness_base + (0.5 - luma) * 0.14, 0.18, 0.98)
    arm_u8 = np.stack(
        (
            np.rint(ao * 255.0).astype(np.uint8),
            np.rint(rough * 255.0).astype(np.uint8),
            np.zeros((size, size), dtype=np.uint8),
            np.full((size, size), 255, dtype=np.uint8),
        ),
        axis=2,
    )
    return norm_u8, arm_u8


def _spray_levels_from_rgba(
    rgba_u8: np.ndarray,
    roughness: float,
    alpha_cutoff: float,
    stem: str,
) -> dict[str, list[np.ndarray]]:
    size = rgba_u8.shape[0]
    pix = rgba_u8.astype(np.float32) / 255.0
    rgb_lin = _srgb_to_linear(pix[..., :3])
    alpha = pix[..., 3]
    luma = rgb_lin @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    # Derive subtle leaf-vein height for normal/AO without distorting cutout silhouette
    height = luma * 0.004 * alpha
    grad = size / 2.0
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * grad
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * grad
    n = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    ao = np.clip(0.76 + 0.24 * luma, 0.65, 1.0)
    r_cur = np.clip(roughness + (0.45 - luma) * 0.10, 0.55, 0.98)

    coverage = float((alpha >= alpha_cutoff).mean())
    premul = rgb_lin * alpha[..., None]
    default_rgb = np.array([0.17, 0.22, 0.067], dtype=np.float32)

    levels: dict[str, list[np.ndarray]] = {"Diffuse": [], "nor_gl": [], "arm": []}
    n_cur = n
    a_cur = alpha[..., None]
    p_cur = premul
    ao_cur = ao
    while True:
        side = a_cur.shape[0]
        rgb_out = np.divide(
            p_cur,
            a_cur,
            out=np.broadcast_to(default_rgb, p_cur.shape).copy(),
            where=a_cur > 1e-6,
        )
        low, high = 0.85, 1.60
        if 8 <= side < size:
            for _ in range(10):
                scale = (low + high) * 0.5
                if (a_cur * scale >= alpha_cutoff).mean() < coverage:
                    low = scale
                else:
                    high = scale
        else:
            high = 1.0
        diff_lvl = np.concatenate((_linear_to_srgb(rgb_out), a_cur * high), axis=2)
        levels["Diffuse"].append(np.rint(np.clip(diff_lvl, 0.0, 1.0) * 255.0).astype(np.uint8))

        n_len = np.clip(np.linalg.norm(n_cur, axis=2), 1e-4, 1.0)
        n_unit = n_cur / n_len[..., None]
        toksvig = np.clip((1.0 - n_len) / (2.0 * np.maximum(n_len, 0.25)), 0.0, 0.5)
        r_mip = np.sqrt(np.clip(r_cur * r_cur + toksvig, 0.0016, 1.0))
        n_lvl = np.concatenate((n_unit * 0.5 + 0.5, np.ones((side, side, 1), dtype=np.float32)), axis=2)
        a_lvl = np.stack((ao_cur, r_mip, np.zeros_like(r_mip), np.ones_like(r_mip)), axis=2)
        levels["nor_gl"].append(np.rint(np.clip(n_lvl, 0.0, 1.0) * 255.0).astype(np.uint8))
        levels["arm"].append(np.rint(np.clip(a_lvl, 0.0, 1.0) * 255.0).astype(np.uint8))

        if side == 1:
            return levels
        nh = side // 2
        a_cur = a_cur.reshape(nh, 2, nh, 2, 1).mean(axis=(1, 3))
        p_cur = p_cur.reshape(nh, 2, nh, 2, 3).mean(axis=(1, 3))
        ao_cur = ao_cur.reshape(nh, 2, nh, 2).mean(axis=(1, 3))
        n_cur = n_cur.reshape(nh, 2, nh, 2, 3).mean(axis=(1, 3))
        r_var = r_cur * r_cur
        r_cur = np.sqrt(r_var.reshape(nh, 2, nh, 2).mean(axis=(1, 3)))


def write_surface_ktx2_triplet(
    surfaces_dir: Path,
    stem: str,
    pil_image: Image.Image,
    roughness_base: float,
    *,
    target_size: int = 512,
    fast: bool = True,
    writer: str = "Survival Lab procedural surface",
) -> None:
    """Compile a procedural PIL surface directly into mipmapped BC7/BC5 KTX2 Diffuse/nor_gl/arm."""
    diff_arr = _upsample_rgba(np.asarray(pil_image.convert("RGBA"), dtype=np.uint8), target_size)
    norm_arr, arm_arr = _synth_normal_and_arm_from_diffuse(stem, diff_arr, roughness_base)
    levels = _make_triplet_mips(diff_arr, norm_arr, arm_arr, pack_height_into_alpha=True)
    jobs: list[dict] = []
    _queue_triplet(jobs, surfaces_dir, stem, levels, fast=fast, writer=writer)
    batch_encode_raw_mips(jobs, zstd_level=9)


def _queue_triplet(
    jobs: list[dict],
    out_dir: Path,
    stem: str,
    levels: dict[str, list[np.ndarray]],
    *,
    fast: bool,
    writer: str,
    normal_suffix: str = "nor_gl",
) -> None:
    jobs.append({
        "format": "bc7-srgb",
        "levels": levels["Diffuse"],
        "output": out_dir / f"{stem}-Diffuse.ktx2",
        "preserve_alpha": True,
        "fast": fast,
        "writer": writer,
    })
    jobs.append({
        "format": "bc5-unorm",
        "levels": levels[normal_suffix],
        "output": out_dir / f"{stem}-{normal_suffix}.ktx2",
        "preserve_alpha": False,
        "fast": fast,
        "writer": writer,
    })
    jobs.append({
        "format": "bc7-unorm",
        "levels": levels["arm"],
        "output": out_dir / f"{stem}-arm.ktx2",
        "preserve_alpha": False,
        "fast": fast,
        "writer": writer,
    })


def _collect_procedural_surfaces(surfaces_dir: Path, veg_dir: Path, tier: str, fast: bool) -> list[dict]:
    jobs: list[dict] = []
    default_size = 1024
    hero_size = 2048 if tier == "2k-hero" else 1024

    def reload_at(size: int, *mod_names: str):
        os.environ["ART_BAKER_SIZE"] = str(size)
        import build_ground_soils
        importlib.reload(build_ground_soils)

        def hook_write(path, levels, srgb, *, writer=b"Survival Lab procedural baker"):
            name = Path(path).name
            if name.endswith("-nor_gl.ktx2") or name.endswith("-normal.ktx2"):
                fmt = "bc5-unorm"
            elif srgb:
                fmt = "bc7-srgb"
            else:
                fmt = "bc7-unorm"
            jobs.append({
                "format": fmt,
                "levels": levels,
                "output": Path(path),
                "preserve_alpha": True,
                "fast": fast,
                "writer": writer.decode("utf-8", errors="ignore") if isinstance(writer, bytes) else str(writer),
            })

        build_ground_soils.write_ktx2 = hook_write
        mods = [build_ground_soils]
        for mod_name in mod_names:
            mod = importlib.import_module(mod_name)
            importlib.reload(mod)
            if hasattr(mod, "write_ktx2"):
                mod.write_ktx2 = hook_write
            mods.append(mod)
        return mods

    # 1. Hero ground soils (natural_substrates + woodland211 + regional_pasture)
    print(f"[compile] baking procedural soils & turf (default={default_size}, hero={hero_size})...")
    bgs, bns = reload_at(hero_size, "build_natural_substrates")
    for name, mean, generate in bns.MATERIALS:
        if name in HERO_2K_FAMILIES:
            levels = bgs.material_levels(*generate(), bns.PERIOD, albedo_mean=mean)
            _queue_triplet(jobs, surfaces_dir, name, levels, fast=fast, writer="Survival Lab natural substrate")
    if hero_size != default_size:
        bgs, bns = reload_at(default_size, "build_natural_substrates")
    for name, mean, generate in bns.MATERIALS:
        if name not in HERO_2K_FAMILIES:
            levels = bgs.material_levels(*generate(), bns.PERIOD, albedo_mean=mean)
            _queue_triplet(jobs, surfaces_dir, name, levels, fast=fast, writer="Survival Lab natural substrate")

    # woodland211-floor at hero_size
    _, bw211 = reload_at(hero_size, "build_woodland211_floor")
    levels_211, _, _ = bw211.bake()
    _queue_triplet(jobs, surfaces_dir, "woodland211-floor", levels_211, fast=fast, writer="Survival Lab woodland floor")

    # regional-pasture (hero) & regional-cut-turf (default)
    _, brt = reload_at(hero_size, "build_regional_turf")
    levels_pasture, _ = brt.bake(brt.PASTURE)
    _queue_triplet(jobs, surfaces_dir, "regional-pasture", levels_pasture, fast=fast, writer="Survival Lab regional turf")
    _, brt = reload_at(default_size, "build_regional_turf")
    levels_cut, _ = brt.bake(brt.CUT)
    _queue_triplet(jobs, surfaces_dir, "regional-cut-turf", levels_cut, fast=fast, writer="Survival Lab regional turf")

    # 2. All remaining 1024^2 procedural surfaces
    for mod_name in (
        "build_ground_soils",
        "build_grounded_soils",
        "build_industrial_yard_surfaces",
        "build_residential208_surfaces",
        "build_residential_limestone",
        "build_tower_dressed_stone",
        "build_apartment_lobby_terrazzo",
        "build_corner_clay_setts",
        "build_door_timber",
    ):
        mods = reload_at(default_size, mod_name) if mod_name != "build_ground_soils" else reload_at(default_size)
        mod = mods[-1]
        if mod_name == "build_industrial_yard_surfaces":
            for name, period, mean, build_fn in (
                ("yard-graded-stone", mod.GRADED_PERIOD, 157.0, mod.graded_stone),
                ("yard-swept-concrete", mod.CONCRETE_PERIOD, 181.0, mod.swept_concrete),
                ("yard-drain-stone", mod.DRAIN_PERIOD, 141.0, mod.drain_stone),
            ):
                levels = mods[0].material_levels(*build_fn(), period, albedo_mean=mean)
                _queue_triplet(jobs, surfaces_dir, name, levels, fast=fast, writer="Survival Lab industrial hardstands")
        elif mod_name == "build_residential208_surfaces":
            for name, repeat, bake_fn in (
                ("residential208-shingles", mod.SHINGLE_REPEAT, mod.shingles),
                ("residential208-clapboard", mod.CLAPBOARD_REPEAT, mod.clapboards),
            ):
                levels = mods[0].material_levels(*bake_fn(), repeat, albedo_mean=185.0)
                _queue_triplet(jobs, surfaces_dir, name, levels, fast=fast, writer="Survival Lab residential surfaces")
        else:
            mod.build(surfaces_dir, None)

    # Modules with custom functions (no build(out, None))
    bgs, bba, bcf, bfc, bls, brf = reload_at(
        default_size,
        "build_bank149_aggregate",
        "build_cinema150_foyer",
        "build_frontage139_concrete",
        "build_library138_surfaces",
        "build_recreation170_fittings",
    )
    for stem, levels, writer in (
        ("bank149-polished-aggregate", bba.mips(*bba.aggregate(), bba.PERIOD), "Survival Lab bank aggregate"),
        ("cinema150-block-parquet", bcf.mips(*bcf.parquet(), bcf.PARQUET_PERIOD), "Survival Lab cinema foyer"),
        ("cinema150-aisle-carpet", bcf.mips(*bcf.carpet(), bcf.CARPET_PERIOD), "Survival Lab cinema foyer"),
        ("frontage139-broom-concrete", bfc.mips(*bfc.concrete(), bfc.PERIOD), "Survival Lab frontage concrete"),
        ("library138-reading-oak", bls.mips(*bls.reading_oak(), bls.OAK_PERIOD), "Survival Lab library floors"),
        ("library138-stair-linoleum", bls.mips(*bls.stair_lino(), bls.LINOLEUM_PERIOD), "Survival Lab library floors"),
        ("recreation170-maple", brf.mips(*brf.maple(), brf.MAPLE_PERIOD), "Survival Lab recreation maple"),
    ):
        _queue_triplet(jobs, surfaces_dir, stem, levels, fast=fast, writer=writer)

    # 3. Character fabrics at 512^2 (0.25-0.36m garment repeats)
    _, bcfab = reload_at(512, "build_character_fabrics")
    bcfab.build(surfaces_dir, None)

    # 4. Water normal map (1024^2 periodic wave field -> BC5_UNORM)
    w_size = 1024
    wy, wx = np.mgrid[0:w_size, 0:w_size] * (2.0 * np.pi / w_size)
    slope_x = np.zeros_like(wx)
    slope_y = np.zeros_like(wx)
    for fx, fy, amplitude, phase in ((6, 2, 0.023, 1.2), (4, -3, 0.014, 2.1), (11, 4, 0.006, 0.3)):
        v = amplitude * np.cos(fx * wx + fy * wy + phase + 0.95 * np.sin(wy) + 0.5 * np.sin(2 * wx - wy))
        slope_x += (fx + np.cos(2 * wx - wy)) * v
        slope_y += (fy + 0.95 * np.cos(wy) - 0.5 * np.cos(2 * wx - wy)) * v
    wn = np.stack((-slope_x, slope_y, np.ones_like(wx)), axis=2)
    wn /= np.linalg.norm(wn, axis=2, keepdims=True)
    w_mips = []
    cur_n = wn.astype(np.float32)
    while True:
        n_len = np.clip(np.linalg.norm(cur_n, axis=2), 1e-4, 1.0)
        n_u = cur_n / n_len[..., None]
        rgba = np.concatenate((n_u * 0.5 + 0.5, np.ones((*n_u.shape[:2], 1), dtype=np.float32)), axis=2)
        w_mips.append(np.rint(np.clip(rgba, 0.0, 1.0) * 255.0).astype(np.uint8))
        if cur_n.shape[0] == 1:
            break
        cur_n = (cur_n[0::2, 0::2] + cur_n[0::2, 1::2] + cur_n[1::2, 0::2] + cur_n[1::2, 1::2]) * 0.25
    jobs.append({
        "format": "bc5-unorm",
        "levels": w_mips,
        "output": surfaces_dir / "water-nor_gl.ktx2",
        "preserve_alpha": False,
        "fast": fast,
        "writer": "Survival Lab water normal generator",
    })

    # 5. Vegetation bark, normal, ARM, spray at 1024^2
    bgs, btm = reload_at(1024, "build_tree_materials")
    for species, make_fn, circ in (("oak", btm.oak_bark, 1.06), ("birch", btm.birch_bark, 0.74)):
        height, colour = make_fn()
        bark_levels = bgs.material_levels(height, colour * 255.0, np.full_like(height, 0.93), circ, albedo_mean=135.0)
        jobs.append({"format": "bc7-srgb", "levels": bark_levels["Diffuse"], "output": veg_dir / f"{species}-bark.ktx2", "preserve_alpha": True, "fast": fast, "writer": "Survival Lab tree bark"})
        jobs.append({"format": "bc5-unorm", "levels": bark_levels["nor_gl"], "output": veg_dir / f"{species}-normal.ktx2", "preserve_alpha": False, "fast": fast, "writer": "Survival Lab tree bark"})
        jobs.append({"format": "bc7-unorm", "levels": bark_levels["arm"], "output": veg_dir / f"{species}-arm.ktx2", "preserve_alpha": False, "fast": fast, "writer": "Survival Lab tree bark"})

    # Birch spray (procedural at 512 -> upsample 1024) + oak spray (from woodland-bough)
    bgs512, btm512 = reload_at(512, "build_tree_materials")
    birch_sp_512 = np.rint(np.clip(btm512.birch_spray(), 0.0, 1.0) * 255.0).astype(np.uint8)
    birch_sp_1024 = _upsample_rgba(birch_sp_512, 1024)
    birch_sp_lvls = _spray_levels_from_rgba(birch_sp_1024, 0.88, 0.38, "birch-spray")
    jobs.append({"format": "bc7-srgb", "levels": birch_sp_lvls["Diffuse"], "output": veg_dir / "birch-spray.ktx2", "preserve_alpha": True, "fast": fast, "writer": "Survival Lab tree foliage"})
    jobs.append({"format": "bc5-unorm", "levels": birch_sp_lvls["nor_gl"], "output": veg_dir / "birch-spray-nor_gl.ktx2", "preserve_alpha": False, "fast": fast, "writer": "Survival Lab tree foliage"})
    jobs.append({"format": "bc7-unorm", "levels": birch_sp_lvls["arm"], "output": veg_dir / "birch-spray-arm.ktx2", "preserve_alpha": False, "fast": fast, "writer": "Survival Lab tree foliage"})

    return jobs


def _collect_poly_haven_jobs(surfaces_dir: Path, tier: str, fast: bool) -> list[dict]:
    print("[compile] decoding & upgrading 17 Poly Haven surface families...")
    to_decode: list[Path] = []
    targets: dict[str, int] = {}
    for asset in POLY_HAVEN_ASSETS:
        target_sz = 2048 if (tier == "2k-hero" and asset in HERO_2K_FAMILIES) else 1024
        targets[asset] = target_sz
        d_path = surfaces_dir / f"{asset}-Diffuse.ktx2"
        n_path = surfaces_dir / f"{asset}-nor_gl.ktx2"
        a_path = surfaces_dir / f"{asset}-arm.ktx2"
        d_hdr, n_hdr, a_hdr = read_ktx2(d_path), read_ktx2(n_path), read_ktx2(a_path)
        already_ok = (
            d_hdr.vk_format == VK_FORMAT_BC7_SRGB_BLOCK
            and n_hdr.vk_format == VK_FORMAT_BC5_UNORM_BLOCK
            and a_hdr.vk_format == VK_FORMAT_BC7_UNORM_BLOCK
            and d_hdr.width == target_sz
        )
        if not already_ok:
            to_decode.extend([d_path, n_path, a_path])

    if not to_decode:
        print("  all 17 Poly Haven families already at target BC7/BC5 resolution")
        return []

    decoded = decode_ktx2_mip0_map(to_decode)
    jobs: list[dict] = []
    for asset in POLY_HAVEN_ASSETS:
        d_path = surfaces_dir / f"{asset}-Diffuse.ktx2"
        if d_path not in decoded:
            continue
        n_path = surfaces_dir / f"{asset}-nor_gl.ktx2"
        a_path = surfaces_dir / f"{asset}-arm.ktx2"
        diff_arr = decoded[d_path]
        norm_arr = decoded[n_path]
        arm_arr = decoded[a_path]

        # Zero dielectric metallic chroma leaks (B < 0.12 -> 0)
        arm_arr[..., 2] = np.where(arm_arr[..., 2] < 31, 0, arm_arr[..., 2])

        # Verify OpenGL +G = up polarity against AO
        ao_f = arm_arr[..., 0].astype(np.float64)
        g_f = norm_arr[..., 1].astype(np.float64) - 127.5
        dao_dv = np.roll(ao_f, -1, axis=0) - np.roll(ao_f, 1, axis=0)
        if ao_f.std() >= 5.0 and g_f.std() >= 3.0:
            corr = float(np.corrcoef(g_f.ravel(), dao_dv.ravel())[0, 1])
            if np.isfinite(corr) and corr < -0.10:
                norm_arr[..., 1] = 255 - norm_arr[..., 1]

        diff_up, norm_up, arm_up = _add_micro_detail_upsample(
            asset, diff_arr, norm_arr, arm_arr, targets[asset]
        )
        levels = _make_triplet_mips(
            diff_up,
            norm_up,
            arm_up,
            pack_height_into_alpha=True,
            zero_dielectric_metal=True,
        )
        _queue_triplet(jobs, surfaces_dir, asset, levels, fast=fast, writer="Survival Lab Poly Haven BC7/BC5 compiler")
    return jobs


def _collect_png_jobs(
    surfaces_dir: Path,
    veg_dir: Path,
    models_dir: Path,
    fast: bool,
    remove_source_pngs: bool,
) -> tuple[list[dict], list[Path]]:
    print("[compile] converting 21 surface PNGs + prairie-understory + woodland-bough...")
    jobs: list[dict] = []
    consumed_pngs: list[Path] = []

    # 1. Paired Diffuse + nor_gl PNGs -> 1024^2 BC7/BC5 triplets
    for stem, rough in PAIRED_PNG_SURFACES.items():
        dp = surfaces_dir / f"{stem}-Diffuse.png"
        np_path = surfaces_dir / f"{stem}-nor_gl.png"
        if not dp.exists():
            continue
        with Image.open(dp) as im:
            diff_arr = _upsample_rgba(np.asarray(im.convert("RGBA"), dtype=np.uint8), 1024)
        with Image.open(np_path) as im:
            norm_arr = _upsample_rgba(np.asarray(im.convert("RGBA"), dtype=np.uint8), 1024)
        _, arm_arr = _synth_normal_and_arm_from_diffuse(stem, diff_arr, rough)
        levels = _make_triplet_mips(diff_arr, norm_arr, arm_arr, pack_height_into_alpha=True)
        _queue_triplet(jobs, surfaces_dir, stem, levels, fast=fast, writer="Survival Lab PNG->BC7/BC5 compiler")
        consumed_pngs.extend([dp, np_path])

    # 2. Single-PNG surfaces -> BC7/BC5 triplets
    for spec, target_sz in ((ARCH_1024_PNG_SURFACES, 1024), (SMALL_512_PNG_SURFACES, 512)):
        for stem, rough in spec.items():
            png_path = surfaces_dir / f"{stem}.png"
            if not png_path.exists():
                continue
            with Image.open(png_path) as im:
                diff_arr = _upsample_rgba(np.asarray(im.convert("RGBA"), dtype=np.uint8), target_sz)
            norm_arr, arm_arr = _synth_normal_and_arm_from_diffuse(stem, diff_arr, rough)
            levels = _make_triplet_mips(diff_arr, norm_arr, arm_arr, pack_height_into_alpha=True)
            _queue_triplet(jobs, surfaces_dir, stem, levels, fast=fast, writer="Survival Lab PNG->BC7/BC5 compiler")
            consumed_pngs.append(png_path)

    # 3. Single-channel utility PNGs (idle-cinema-canvas, kettle-vapour)
    cinema_png = surfaces_dir / "idle-cinema-canvas.png"
    if cinema_png.exists():
        with Image.open(cinema_png) as im:
            arr = _upsample_rgba(np.asarray(im.convert("RGBA"), dtype=np.uint8), 512)
        lvls = _make_triplet_mips(arr, np.full_like(arr, [128, 128, 255, 255]), np.full_like(arr, [255, 200, 0, 255]))
        jobs.append({"format": "bc7-srgb", "levels": lvls["Diffuse"], "output": surfaces_dir / "idle-cinema-canvas-Diffuse.ktx2", "preserve_alpha": True, "fast": fast, "writer": "Survival Lab cinema canvas"})
        consumed_pngs.append(cinema_png)

    kettle_png = surfaces_dir / "kettle-vapour.png"
    if kettle_png.exists():
        with Image.open(kettle_png) as im:
            arr = np.asarray(im.convert("RGBA"), dtype=np.uint8)
        # Preserve original alpha in Diffuse
        cur_rgb = _srgb_to_linear(arr[..., :3].astype(np.float32) / 255.0)
        cur_a = arr[..., 3].astype(np.float32) / 255.0
        k_mips = []
        while True:
            out = np.concatenate((_linear_to_srgb(cur_rgb), cur_a[..., None]), axis=2)
            k_mips.append(np.rint(np.clip(out, 0.0, 1.0) * 255.0).astype(np.uint8))
            if cur_rgb.shape[0] == 1:
                break
            cur_rgb = _halve_periodic(cur_rgb)
            cur_a = _halve_periodic(cur_a)
        jobs.append({"format": "bc7-srgb", "levels": k_mips, "output": surfaces_dir / "kettle-vapour-Diffuse.ktx2", "preserve_alpha": True, "fast": fast, "writer": "Survival Lab kettle vapour"})
        consumed_pngs.append(kettle_png)

    # 4. Foliage PNGs: prairie-understory.png + woodland-bough.png -> kits/vegetation/*.ktx2
    for stem, cutoff, rough in (
        ("prairie-understory", 0.45, 0.92),
        ("woodland-bough", 0.38, 0.90),
    ):
        src_png = models_dir / f"{stem}.png"
        if src_png.exists():
            with Image.open(src_png) as im:
                arr = _upsample_rgba(np.asarray(im.convert("RGBA"), dtype=np.uint8), 1024)
            consumed_pngs.append(src_png)
        else:
            existing = veg_dir / f"{stem}-Diffuse.ktx2"
            if not existing.exists():
                continue
            arr = _upsample_rgba(decode_ktx2_mip0_map([existing])[existing], 1024)
        lvls = _spray_levels_from_rgba(arr, rough, cutoff, stem)
        _queue_triplet(jobs, veg_dir, stem, lvls, fast=fast, writer="Survival Lab vegetation foliage")
        if stem == "woodland-bough":
            jobs.append({"format": "bc7-srgb", "levels": lvls["Diffuse"], "output": veg_dir / "oak-spray.ktx2", "preserve_alpha": True, "fast": fast, "writer": "Survival Lab oak foliage"})
            jobs.append({"format": "bc5-unorm", "levels": lvls["nor_gl"], "output": veg_dir / "oak-spray-nor_gl.ktx2", "preserve_alpha": False, "fast": fast, "writer": "Survival Lab oak foliage"})
            jobs.append({"format": "bc7-unorm", "levels": lvls["arm"], "output": veg_dir / "oak-spray-arm.ktx2", "preserve_alpha": False, "fast": fast, "writer": "Survival Lab oak foliage"})

    if not remove_source_pngs:
        consumed_pngs = []
    return jobs, consumed_pngs


def _build_water_normal_job(surfaces_dir: Path, *, size: int = 1024, fast: bool = True) -> dict:
    wy, wx = np.mgrid[0:size, 0:size] * (2.0 * np.pi / size)
    slope_x = np.zeros_like(wx)
    slope_y = np.zeros_like(wx)
    for fx, fy, amplitude, phase in ((6, 2, 0.023, 1.2), (4, -3, 0.014, 2.1), (11, 4, 0.006, 0.3)):
        v = amplitude * np.cos(fx * wx + fy * wy + phase + 0.95 * np.sin(wy) + 0.5 * np.sin(2 * wx - wy))
        slope_x += (fx + np.cos(2 * wx - wy)) * v
        slope_y += (fy + 0.95 * np.cos(wy) - 0.5 * np.cos(2 * wx - wy)) * v
    wn = np.stack((-slope_x, slope_y, np.ones_like(wx)), axis=2)
    wn /= np.linalg.norm(wn, axis=2, keepdims=True)
    w_mips = []
    cur_n = wn.astype(np.float32)
    while True:
        n_len = np.clip(np.linalg.norm(cur_n, axis=2), 1e-4, 1.0)
        n_u = cur_n / n_len[..., None]
        rgba = np.concatenate((n_u * 0.5 + 0.5, np.ones((*n_u.shape[:2], 1), dtype=np.float32)), axis=2)
        w_mips.append(np.rint(np.clip(rgba, 0.0, 1.0) * 255.0).astype(np.uint8))
        if cur_n.shape[0] == 1:
            break
        cur_n = (cur_n[0::2, 0::2] + cur_n[0::2, 1::2] + cur_n[1::2, 0::2] + cur_n[1::2, 1::2]) * 0.25
    return {
        "format": "bc5-unorm",
        "levels": w_mips,
        "output": surfaces_dir / "water-nor_gl.ktx2",
        "preserve_alpha": False,
        "fast": fast,
        "writer": "Survival Lab water normal generator",
    }


def _collect_rgba8_vegetation_upgrade_jobs(veg_dir: Path, *, fast: bool = True) -> list[dict]:
    """Transcode any remaining uncompressed RGBA8 vegetation KTX2 files to BC7/BC5 + Zstd."""
    jobs: list[dict] = []
    if not veg_dir.is_dir():
        return jobs
    for path in sorted(veg_dir.glob("*.ktx2")):
        img = read_ktx2(path)
        if not img.is_rgba8:
            continue
        levels = img.level_arrays()
        name = path.name
        if name.endswith("-nor_gl.ktx2") or name.endswith("-normal.ktx2"):
            fmt = "bc5-unorm"
            preserve_alpha = False
        elif name.endswith("-arm.ktx2"):
            fmt = "bc7-unorm"
            preserve_alpha = False
            for lvl in levels:
                lvl[..., 2] = np.where(lvl[..., 2] < 31, 0, lvl[..., 2])
        else:
            fmt = "bc7-srgb"
            preserve_alpha = True
        jobs.append({
            "format": fmt,
            "levels": levels,
            "output": path,
            "preserve_alpha": preserve_alpha,
            "fast": fast,
            "writer": "Survival Lab vegetation BC7/BC5 compiler",
        })
    return jobs


def repair_vegetation_rgba8_and_water(assets_dir: Path, *, fast: bool = True) -> dict:
    """Transcode RGBA8 vegetation KTX2s to BC7/BC5 and re-bake water-nor_gl.ktx2 at 1024^2."""
    surfaces_dir = assets_dir / "kits/surfaces"
    veg_dir = assets_dir / "kits/vegetation"
    jobs = _collect_rgba8_vegetation_upgrade_jobs(veg_dir, fast=fast)
    jobs.append(_build_water_normal_job(surfaces_dir, size=1024, fast=fast))
    print(f"[repair] encoding {len(jobs)} KTX2 textures via art_baker (BC7/BC5 + Zstd)...")
    batch_encode_raw_mips(jobs, zstd_level=9)
    return {"encoded": [j["output"].relative_to(assets_dir).as_posix() for j in jobs]}


def compile_characters(
    assets_dir: Path,
    *,
    fast: bool = True,
    rebake_vat: bool = True,
    rebake_wardrobe_lod1: bool = False,
) -> dict:
    """Compile canonical CC0 v3 character/wardrobe GLBs, 2D KTX2 PBR textures, VAT & manifest."""
    from bake_characters_v3 import (
        bake_character_textures_v3,
        bake_characters_v3,
        verify_hair_alpha_coverage,
        write_character_manifest,
    )
    from bake_vat import bake_vat_assets
    from check_fixture_catalog import check_char_vram

    char_dir = assets_dir / "kits/characters"
    tex_dir = char_dir / "textures"
    print("[compile] validating/baking CC0 v3 character & wardrobe 2D KTX2 BC7/BC5 textures...")
    tex_paths = bake_character_textures_v3(tex_dir, fast=fast, overwrite_existing=False)
    hair_cov = verify_hair_alpha_coverage(tex_dir / "hair_strands-Diffuse.ktx2")
    print(f"[compile] hair_strands-Diffuse.ktx2 alpha<128 coverage = {hair_cov * 100:.1f}%")
    bake_res = bake_characters_v3(
        assets_dir,
        rebake_textures=False,
        rebake_wardrobe_lod1=rebake_wardrobe_lod1 or not (char_dir / "modular_wardrobe_v3_lod1.glb").is_file(),
        rebake_vat=False,
        fast=fast,
    )
    vat_manifest = bake_vat_assets(char_dir, encode_billboard_bc7=True) if rebake_vat else None
    manifest = write_character_manifest(assets_dir)
    vram_report = check_char_vram(assets_dir)
    print(
        f"[verify-characters] ktx2_textures={len(tex_paths)} "
        f"vram={vram_report['total_mib']:.2f}/{vram_report['budget_mib']:.1f} MiB "
        f"passed={vram_report['passed']}"
    )
    if not vram_report["passed"]:
        raise RuntimeError(f"character VRAM check failed: {vram_report['errors'][:5]}")
    return {
        "textures": len(tex_paths),
        "hair_alpha_cutout": round(hair_cov, 4),
        "v3_bake": {k: v for k, v in bake_res.items() if k != "manifest"},
        "vat": vat_manifest is not None,
        "manifest_schema": manifest["schema_version"],
        "vram": vram_report,
    }


def compile_all(
    assets_dir: Path,
    *,
    tier: str = "2k-hero",
    fast: bool = True,
    with_decals: bool = True,
    with_characters: bool = False,
    remove_source_pngs: bool = True,
) -> None:
    surfaces_dir = assets_dir / "kits/surfaces"
    veg_dir = assets_dir / "kits/vegetation"
    models_dir = assets_dir / "kits/models"
    decals_dir = assets_dir / "kits/decals"

    jobs: list[dict] = []
    jobs.extend(_collect_poly_haven_jobs(surfaces_dir, tier, fast))
    jobs.extend(_collect_procedural_surfaces(surfaces_dir, veg_dir, tier, fast))
    png_jobs, consumed_pngs = _collect_png_jobs(surfaces_dir, veg_dir, models_dir, fast, remove_source_pngs)
    jobs.extend(png_jobs)

    print(f"[compile] encoding {len(jobs)} KTX2 textures via art_baker (BC7/BC5 + Zstd)...")
    batch_encode_raw_mips(jobs, zstd_level=9)

    for png in consumed_pngs:
        if png.exists():
            png.unlink()

    if with_decals:
        build_decals(decals_dir, zstd_level=9)

    if with_characters:
        compile_characters(assets_dir, fast=fast, rebake_vat=True)

    # Verify gates
    norm_report = check_normal_polarity(assets_dir)
    mip_report = check_mipmaps(assets_dir, strict_p2=True)
    print(
        f"[verify] normals={norm_report['checked']} passed={norm_report['passed']} | "
        f"ktx2={mip_report['ktx2_checked']} rgba8={mip_report['rgba8_ktx2']} "
        f"bc7={mip_report['bc7_ktx2']} bc5={mip_report['bc5_ktx2']} "
        f"vram={mip_report['surface_veg_vram_mib']} MiB "
        f"chroma_leaks={mip_report['dielectric_chroma_leaks']} "
        f"unmipmapped_pngs={mip_report['unmipmapped_surface_pngs']}"
    )
    if not norm_report["passed"]:
        raise RuntimeError(f"normal polarity check failed: {norm_report['errors'][:5]}")
    if not mip_report["passed"]:
        raise RuntimeError(f"mipmap/BC7/VRAM check failed: {mip_report['errors'][:5]}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assets", type=Path, default=REPO_ROOT / "assets")
    parser.add_argument("--tier", choices=("2k-hero", "1k"), default="2k-hero")
    parser.add_argument("--high-quality", action="store_true", help="Use slower BC7 basic profile instead of fast")
    parser.add_argument("--skip-decals", action="store_true")
    parser.add_argument("--with-characters", action="store_true", help="Also compile character/wardrobe KTX2 arrays & VAT")
    parser.add_argument("--characters-only", action="store_true", help="Only compile character/wardrobe KTX2 arrays & VAT")
    parser.add_argument("--repair-foliage-water", action="store_true", help="Transcode RGBA8 vegetation KTX2s to BC7/BC5 and re-bake 1024^2 water-nor_gl.ktx2")
    parser.add_argument("--keep-pngs", action="store_true")
    args = parser.parse_args()
    assets = args.assets.resolve()
    if args.repair_foliage_water:
        rep = repair_vegetation_rgba8_and_water(assets, fast=not args.high_quality)
        print(f"[repair] updated {len(rep['encoded'])} KTX2 files: {rep['encoded']}")
        return 0
    if args.characters_only:
        compile_characters(assets, fast=not args.high_quality, rebake_vat=True)
        return 0
    compile_all(
        assets,
        tier=args.tier,
        fast=not args.high_quality,
        with_decals=not args.skip_decals,
        with_characters=args.with_characters,
        remove_source_pngs=not args.keep_pngs,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
