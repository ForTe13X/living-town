"""Generate 20 mipmapped BC7/BC5 PBR weathering decal sets under assets/kits/decals/."""

from __future__ import annotations

import json
from pathlib import Path
import sys

import numpy as np

ART_PIPELINE_DIR = Path(__file__).resolve().parent
if str(ART_PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(ART_PIPELINE_DIR))

from build_ground_soils import linear_to_srgb, srgb_to_linear
from ktx2_io import batch_encode_raw_mips


def _value_noise(rng: np.random.Generator, size: int, waves: int) -> np.ndarray:
    grid = rng.random((waves, waves), dtype=np.float32)
    loc = (np.arange(size, dtype=np.float32) + 0.5) * (waves / size)
    c0 = np.floor(loc).astype(np.int32)
    t = loc - c0
    w = (t * t * t * (10.0 + t * (-15.0 + 6.0 * t))).astype(np.float32)
    c1 = (c0 + 1) % waves
    row = grid[:, c0] * (1.0 - w) + grid[:, c1] * w
    return row[c0, :] * (1.0 - w[:, None]) + row[c1, :] * w[:, None]


def _fbm(rng: np.random.Generator, size: int, octaves: tuple[tuple[int, float], ...]) -> np.ndarray:
    acc = np.zeros((size, size), dtype=np.float32)
    wsum = 0.0
    for waves, weight in octaves:
        acc += weight * _value_noise(rng, size, waves)
        wsum += weight
    return acc / max(wsum, 1e-6)


def _decal_mips(
    rgb: np.ndarray,
    alpha: np.ndarray,
    height: np.ndarray,
    roughness: np.ndarray,
    ao: np.ndarray,
    period_m: float,
) -> dict[str, list[np.ndarray]]:
    size = rgb.shape[0]
    lin_rgb = srgb_to_linear(np.clip(rgb, 0.0, 1.0))
    alpha = np.clip(alpha, 0.0, 1.0).astype(np.float32)
    ao = np.clip(ao, 0.35, 1.0).astype(np.float32)
    rough = np.clip(roughness, 0.04, 0.99).astype(np.float32)

    grad_scale = size / (2.0 * max(period_m, 0.1))
    # Clamp edges instead of wrapping for non-tiling decals
    hp = np.pad(height, 1, mode="edge")
    dx = (hp[1:-1, 2:] - hp[1:-1, :-2]) * grad_scale
    dy = (hp[2:, 1:-1] - hp[:-2, 1:-1]) * grad_scale
    n_cur = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
    n_cur /= np.linalg.norm(n_cur, axis=2, keepdims=True)
    # Fade normal perturbation cleanly where decal alpha approaches zero
    n_cur = n_cur * alpha[..., None] + np.array([0.0, 0.0, 1.0], dtype=np.float32) * (1.0 - alpha[..., None])
    n_cur /= np.linalg.norm(n_cur, axis=2, keepdims=True)

    r_cur = rough
    levels: dict[str, list[np.ndarray]] = {"Diffuse": [], "nor_gl": [], "arm": []}
    while True:
        n_len = np.clip(np.linalg.norm(n_cur, axis=2), 1e-4, 1.0)
        n_unit = n_cur / n_len[..., None]
        toksvig = np.clip((1.0 - n_len) / (2.0 * np.maximum(n_len, 0.25)), 0.0, 0.5)
        r_mip = np.sqrt(np.clip(r_cur * r_cur + toksvig, 0.0016, 1.0))

        diff_rgba = np.concatenate((linear_to_srgb(lin_rgb), alpha[..., None]), axis=2)
        n_rgba = np.concatenate((n_unit * 0.5 + 0.5, np.ones((*alpha.shape, 1), dtype=np.float32)), axis=2)
        arm_rgba = np.stack((ao, r_mip, np.zeros_like(r_mip), np.ones_like(r_mip)), axis=2)

        levels["Diffuse"].append(np.rint(np.clip(diff_rgba, 0.0, 1.0) * 255.0).astype(np.uint8))
        levels["nor_gl"].append(np.rint(np.clip(n_rgba, 0.0, 1.0) * 255.0).astype(np.uint8))
        levels["arm"].append(np.rint(np.clip(arm_rgba, 0.0, 1.0) * 255.0).astype(np.uint8))

        if lin_rgb.shape[0] == 1:
            return levels

        def box2(arr: np.ndarray) -> np.ndarray:
            return 0.25 * (arr[0::2, 0::2] + arr[0::2, 1::2] + arr[1::2, 0::2] + arr[1::2, 1::2])

        lin_rgb = box2(lin_rgb)
        alpha = box2(alpha)
        ao = box2(ao)
        n_cur = box2(n_cur)
        r_cur = np.sqrt(box2(r_cur * r_cur))


def _coords(size: int) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    y, x = np.mgrid[0:size, 0:size].astype(np.float32)
    u = (x + 0.5) / size * 2.0 - 1.0
    v = (y + 0.5) / size * 2.0 - 1.0
    r = np.sqrt(u * u + v * v)
    return u, v, r


def _gen_plinth_damp(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    n = _fbm(rng, size, ((5, 0.55), (13, 0.30), (31, 0.15)))
    fine = _value_noise(rng, size, 61)
    # Bottom-heavy rising damp band (v = +1 at bottom)
    tide = np.clip((v + 0.65) * 0.62 + (n - 0.5) * 0.55, 0.0, 1.0)
    edge_x = np.clip(1.0 - np.abs(u) ** 2.4, 0.0, 1.0)
    alpha = np.clip(tide * edge_x * (0.55 + 0.45 * fine), 0.0, 0.88)
    efflor = np.clip(1.0 - np.abs(tide - 0.42) * 8.0, 0.0, 1.0) * fine
    rgb = np.stack((0.18 + 0.22 * efflor, 0.17 + 0.22 * efflor, 0.15 + 0.20 * efflor), axis=2)
    height = 0.002 * fine + 0.0015 * efflor
    rough = 0.46 + 0.34 * (1.0 - tide) + 0.18 * efflor
    ao = 0.72 + 0.22 * (1.0 - tide)
    return rgb, alpha, height, rough, ao, 1.2


def _gen_plinth_moss(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    clump = _fbm(rng, size, ((7, 0.45), (19, 0.35), (47, 0.20)))
    tuft = _value_noise(rng, size, 89)
    mask = np.clip((clump - 0.34) * 3.2, 0.0, 1.0)
    edge = np.clip(1.0 - np.abs(u) ** 2.2, 0.0, 1.0) * np.clip((v + 0.85) * 0.75, 0.0, 1.0)
    alpha = np.clip(mask * edge * (0.65 + 0.35 * tuft), 0.0, 0.94)
    rgb = np.stack(
        (0.16 + 0.12 * tuft, 0.26 + 0.16 * clump + 0.10 * tuft, 0.10 + 0.06 * tuft),
        axis=2,
    )
    height = (0.004 * clump + 0.003 * tuft) * alpha
    rough = 0.88 + 0.08 * tuft
    ao = 0.68 + 0.26 * tuft
    return rgb, alpha, height, rough, ao, 1.0


def _gen_curb_dirt(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    grit = _fbm(rng, size, ((6, 0.45), (17, 0.35), (53, 0.20)))
    speck = _value_noise(rng, size, 113)
    band = np.exp(-((v - 0.1) * 1.9) ** 2) * np.clip(1.0 - np.abs(u) ** 3.0, 0.0, 1.0)
    alpha = np.clip(band * (0.45 + 0.65 * grit), 0.0, 0.86)
    rgb = np.stack((0.26 + 0.14 * speck, 0.24 + 0.12 * speck, 0.20 + 0.10 * speck), axis=2)
    height = 0.003 * grit + 0.002 * speck
    rough = 0.84 + 0.11 * speck
    ao = 0.70 + 0.24 * (1.0 - band)
    return rgb, alpha, height, rough, ao, 1.6


def _gen_leaf_scatter(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    rgb = np.full((size, size, 3), 0.35, dtype=np.float32)
    alpha = np.zeros((size, size), dtype=np.float32)
    height = np.zeros((size, size), dtype=np.float32)
    rough = np.full((size, size), 0.82, dtype=np.float32)
    ao = np.ones((size, size), dtype=np.float32)
    palette = np.array(
        [[0.52, 0.30, 0.13], [0.46, 0.24, 0.11], [0.58, 0.41, 0.16], [0.36, 0.25, 0.14]],
        dtype=np.float32,
    )
    yy, xx = np.mgrid[0:size, 0:size].astype(np.float32)
    for _ in range(95):
        cx = rng.uniform(0.18 * size, 0.82 * size)
        cy = rng.uniform(0.18 * size, 0.82 * size)
        dist_center = np.hypot((cx / size - 0.5), (cy / size - 0.5))
        if rng.random() < dist_center * 1.4:
            continue
        ang = rng.uniform(0, 2 * np.pi)
        hl = rng.uniform(0.035, 0.075) * size
        hw = hl * rng.uniform(0.35, 0.55)
        dx, dy = xx - cx, yy - cy
        ca, sa = np.cos(ang), np.sin(ang)
        lu = (ca * dx + sa * dy) / hl
        lv = (-sa * dx + ca * dy) / hw
        shape = np.maximum(0.0, 1.0 - lu * lu) ** 0.7 - np.abs(lv)
        mask = np.clip(shape * 5.0, 0.0, 1.0)
        if not mask.any():
            continue
        col = palette[rng.integers(len(palette))] * rng.uniform(0.85, 1.15)
        rgb = rgb * (1.0 - mask[..., None]) + col * mask[..., None]
        alpha = np.maximum(alpha, mask * 0.94)
        height += mask * 0.003 * (0.5 + 0.5 * np.abs(lv))
        rough = rough * (1.0 - mask) + rng.uniform(0.72, 0.90) * mask
    ao = np.clip(0.76 + 0.24 * (height / max(float(height.max()), 1e-5)), 0.74, 1.0)
    return rgb, alpha, height, rough, ao, 1.2


def _gen_tar_crack(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    warp = _fbm(rng, size, ((5, 0.6), (13, 0.4))) - 0.5
    crack1 = np.abs(v + 0.28 * np.sin(u * 4.2 + seed) + 0.35 * warp)
    crack2 = np.abs(u - 0.25 + 0.32 * np.cos(v * 5.1) + 0.30 * warp)
    d = np.minimum(crack1, crack2 * 1.35)
    taper = np.clip(1.0 - (u * u + v * v) * 0.95, 0.0, 1.0)
    mask = np.clip((0.036 - d) * 65.0, 0.0, 1.0) * taper
    alpha = np.clip(mask * 0.92, 0.0, 1.0)
    rgb = np.full((size, size, 3), 0.055, dtype=np.float32)
    height = -0.002 * alpha
    rough = np.full((size, size), 0.24, dtype=np.float32)
    ao = 1.0 - 0.35 * alpha
    return rgb, alpha, height, rough, ao, 1.8


def _gen_patched_tarmac(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    n = _fbm(rng, size, ((7, 0.5), (23, 0.3), (67, 0.2)))
    grit = _value_noise(rng, size, 113)
    box = np.maximum(np.abs(u) / 0.72, np.abs(v) / 0.64) + (n - 0.5) * 0.16
    alpha = np.clip((1.0 - box) * 8.0, 0.0, 0.93)
    base = 0.09 + 0.05 * grit + 0.03 * n
    rgb = np.stack((base, base * 0.99, base * 0.97), axis=2)
    height = 0.004 * grit * alpha
    rough = 0.74 + 0.16 * grit
    ao = 0.85 + 0.12 * n
    return rgb, alpha, height, rough, ao, 2.0


def _gen_tire_skid(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    streak = _value_noise(rng, size, 29)
    fine = _value_noise(rng, size, 97)
    tread = 0.75 + 0.25 * np.sin(u * 42.0)
    track = np.exp(-((u - 0.34) * 6.5) ** 2) + np.exp(-((u + 0.34) * 6.5) ** 2)
    fade_v = np.clip(1.0 - np.abs(v) ** 2.2, 0.0, 1.0)
    alpha = np.clip(track * tread * fade_v * (0.45 + 0.55 * streak) * 0.72, 0.0, 0.80)
    rgb = np.full((size, size, 3), 0.06, dtype=np.float32) + 0.02 * fine[..., None]
    height = 0.0004 * tread * alpha
    rough = 0.62 + 0.18 * fine
    ao = 1.0 - 0.18 * alpha
    return rgb, alpha, height, rough, ao, 1.8


def _gen_oil_drip(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, r = _coords(size)
    n = _fbm(rng, size, ((5, 0.55), (15, 0.30), (37, 0.15)))
    blob = 1.0 - (r * 1.45 + (n - 0.5) * 0.45)
    alpha = np.clip(blob * 3.5, 0.0, 0.85)
    # Subtle warm/cool oil sheen variation
    rgb = np.stack((0.05 + 0.02 * u, 0.05 + 0.02 * n, 0.06 + 0.02 * v), axis=2)
    height = 0.0003 * alpha
    rough = 0.18 + 0.15 * (1.0 - alpha)
    ao = 1.0 - 0.25 * alpha
    return rgb, alpha, height, rough, ao, 0.9


def _gen_mud_track(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    n = _fbm(rng, size, ((7, 0.5), (21, 0.3), (61, 0.2)))
    lug = 0.5 + 0.5 * np.sin(v * 34.0 + np.abs(u) * 6.0)
    track = (np.exp(-((u - 0.32) * 5.2) ** 2) + np.exp(-((u + 0.32) * 5.2) ** 2)) * (0.55 + 0.45 * lug)
    fade = np.clip(1.0 - np.abs(v) ** 2.4, 0.0, 1.0)
    alpha = np.clip(track * fade * (0.40 + 0.65 * n), 0.0, 0.88)
    rgb = np.stack((0.24 + 0.08 * n, 0.18 + 0.06 * n, 0.12 + 0.04 * n), axis=2)
    height = 0.0045 * track * fade * n
    rough = 0.72 + 0.18 * (1.0 - n)
    ao = 0.72 + 0.22 * (1.0 - alpha)
    return rgb, alpha, height, rough, ao, 1.6


def _gen_puddle(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    _, _, r = _coords(size)
    n = _fbm(rng, size, ((5, 0.6), (11, 0.28), (27, 0.12)))
    rad = r * 1.28 + (n - 0.5) * 0.38
    alpha = np.clip((1.0 - rad) * 4.2, 0.0, 0.78)
    core = np.clip((0.75 - rad) * 4.0, 0.0, 1.0)
    rgb = np.stack((0.10 - 0.03 * core, 0.11 - 0.03 * core, 0.12 - 0.02 * core), axis=2)
    height = 0.0005 * (1.0 - core) * alpha
    rough = 0.06 * core + 0.36 * (1.0 - core)
    ao = np.full((size, size), 0.90, dtype=np.float32)
    return rgb, alpha, height, rough, ao, 2.2


def _gen_crosswalk_wear(seed: int, size: int) -> tuple:
    rng = np.random.default_rng(seed)
    u, v, _ = _coords(size)
    chip = _fbm(rng, size, ((9, 0.45), (27, 0.35), (71, 0.20)))
    paint = np.clip((chip - 0.28) * 3.0, 0.0, 1.0)
    rect = np.clip(1.0 - np.abs(u) ** 6.0, 0.0, 1.0) * np.clip(1.0 - np.abs(v) ** 6.0, 0.0, 1.0)
    alpha = np.clip(paint * rect * 0.85, 0.0, 1.0)
    rgb = np.stack((0.74 + 0.08 * chip, 0.73 + 0.08 * chip, 0.69 + 0.08 * chip), axis=2)
    height = 0.0018 * alpha
    rough = 0.68 + 0.16 * (1.0 - chip)
    ao = 0.92 + 0.08 * chip
    return rgb, alpha, height, rough, ao, 1.5


DECAL_SPECS = (
    ("plinth-damp-01", "plinth_damp", (2.4, 0.65), 256, 1001, _gen_plinth_damp),
    ("plinth-damp-02", "plinth_damp", (2.8, 0.70), 256, 1002, _gen_plinth_damp),
    ("plinth-moss-01", "plinth_moss", (1.8, 0.55), 256, 1003, _gen_plinth_moss),
    ("plinth-moss-02", "plinth_moss", (2.2, 0.60), 256, 1004, _gen_plinth_moss),
    ("curb-gutter-dirt-01", "curb_dirt", (3.2, 0.75), 256, 1005, _gen_curb_dirt),
    ("curb-gutter-dirt-02", "curb_dirt", (2.6, 0.70), 256, 1006, _gen_curb_dirt),
    ("leaf-scatter-01", "leaf_scatter", (1.6, 1.6), 256, 1007, _gen_leaf_scatter),
    ("leaf-scatter-02", "leaf_scatter", (2.0, 2.0), 256, 1008, _gen_leaf_scatter),
    ("asphalt-tar-crack-01", "tar_crack", (2.4, 2.4), 256, 1009, _gen_tar_crack),
    ("asphalt-tar-crack-02", "tar_crack", (2.8, 2.8), 256, 1010, _gen_tar_crack),
    ("patched-tarmac-01", "patched_tarmac", (2.2, 1.8), 256, 1011, _gen_patched_tarmac),
    ("patched-tarmac-02", "patched_tarmac", (2.8, 2.1), 256, 1012, _gen_patched_tarmac),
    ("tire-skid-01", "tire_skid", (1.6, 3.6), 256, 1013, _gen_tire_skid),
    ("tire-skid-02", "tire_skid", (1.8, 4.2), 256, 1014, _gen_tire_skid),
    ("oil-drip-01", "oil_drip", (0.95, 0.95), 256, 1015, _gen_oil_drip),
    ("oil-drip-02", "oil_drip", (1.25, 1.15), 256, 1016, _gen_oil_drip),
    ("mud-track-01", "mud_track", (1.6, 3.0), 256, 1017, _gen_mud_track),
    ("mud-track-02", "mud_track", (1.8, 3.4), 256, 1018, _gen_mud_track),
    ("puddle-01", "puddle", (2.6, 2.4), 256, 1019, _gen_puddle),
    ("crosswalk-wear-01", "crosswalk_wear", (0.65, 2.4), 256, 1020, _gen_crosswalk_wear),
)


def build_decals(output_dir: Path, *, zstd_level: int = 9) -> Path:
    output_dir.mkdir(parents=True, exist_ok=True)
    jobs: list[dict] = []
    manifest_entries: list[dict] = []
    writer = "Survival Lab weathering decal baker"

    for decal_id, category, size_m, tex_size, seed, gen in DECAL_SPECS:
        rgb, alpha, height, rough, ao, period = gen(seed, tex_size)
        levels = _decal_mips(rgb, alpha, height, rough, ao, period)
        diff_rel = f"kits/decals/{decal_id}-Diffuse.ktx2"
        norm_rel = f"kits/decals/{decal_id}-nor_gl.ktx2"
        arm_rel = f"kits/decals/{decal_id}-arm.ktx2"

        jobs.append({
            "format": "bc7-srgb",
            "levels": levels["Diffuse"],
            "output": output_dir / f"{decal_id}-Diffuse.ktx2",
            "preserve_alpha": True,
            "fast": True,
            "writer": writer,
        })
        jobs.append({
            "format": "bc5-unorm",
            "levels": levels["nor_gl"],
            "output": output_dir / f"{decal_id}-nor_gl.ktx2",
            "preserve_alpha": False,
            "fast": True,
            "writer": writer,
        })
        jobs.append({
            "format": "bc7-unorm",
            "levels": levels["arm"],
            "output": output_dir / f"{decal_id}-arm.ktx2",
            "preserve_alpha": False,
            "fast": True,
            "writer": writer,
        })
        manifest_entries.append({
            "id": decal_id,
            "category": category,
            "size_m": list(size_m),
            "roughness": round(float(rough[alpha > 0.2].mean() if (alpha > 0.2).any() else 0.7), 3),
            "diffuse": diff_rel,
            "normal": norm_rel,
            "arm": arm_rel,
        })

    batch_encode_raw_mips(jobs, zstd_level=zstd_level)
    manifest_path = output_dir / "manifest.json"
    manifest_path.write_text(
        json.dumps({"schema_version": 1, "decals": manifest_entries}, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"wrote {len(manifest_entries)} BC7/BC5 decal sets -> {output_dir}")
    return manifest_path


if __name__ == "__main__":
    build_decals(Path(__file__).resolve().parents[2] / "assets/kits/decals")
