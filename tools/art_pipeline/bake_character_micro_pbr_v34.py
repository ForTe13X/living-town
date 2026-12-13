"""v34 Seamless 1024x1024 BC7/BC5 + Zstd Character Micro-Detail PBR Baker.

Eliminates smooth plastic skin, helmet hair, and uniform flat coat shading on our 27-joint /
10-FACS rigged characters by baking 3 physically calibrated 1024x1024 seamless PBR triplets
under `assets/kits/surfaces/`:
  1. `person-human-skin-{Diffuse,nor_gl,arm}.ktx2` — fine organic dermal pores, micro-creases,
     warm capillary subtle mottling, and calibrated skin roughness (0.42..0.58)
  2. `person-hair-strands-{Diffuse,nor_gl,arm}.ktx2` — fine combed directional hair strand normal
     relief and lengthwise anisotropic sheen roughness (0.34..0.54)
  3. `person-wool-tweed-{Diffuse,nor_gl,arm}.ktx2` — authentic Parisian herringbone wool-tweed
     coat weave with yarn micro-slubs, deep crevice AO, and soft matte roughness (0.76..0.92)
"""
from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
from PIL import Image

REPO_ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = REPO_ROOT / "tools"
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from art_pipeline import ktx2_io  # noqa: E402

SURFACES_DIR = REPO_ROOT / "assets" / "kits" / "surfaces"
SIZE = 1024


def periodic_bandpass(size: int, seed: int, f_lo: float, f_hi: float, aniso_x: float = 1.0, aniso_y: float = 1.0) -> np.ndarray:
    rng = np.random.default_rng(seed)
    white = rng.standard_normal((size, size)).astype(np.float32)
    spec = np.fft.rfft2(white)
    fy = np.fft.fftfreq(size)[:, None] * size * aniso_y
    fx = np.fft.rfftfreq(size)[None, :] * size * aniso_x
    r = np.sqrt(fx * fx + fy * fy)
    mask = np.exp(-((r / max(f_hi, 1.0)) ** 2)) * (1.0 - np.exp(-((r / max(f_lo, 0.5)) ** 2)))
    out = np.fft.irfft2(spec * mask, s=(size, size)).astype(np.float32)
    lo, hi = float(out.min()), float(out.max())
    return (out - lo) / max(1e-6, hi - lo)


def height_to_normal_gl(h: np.ndarray, strength: float) -> np.ndarray:
    gx = (np.roll(h, -1, axis=1) - np.roll(h, 1, axis=1)) * 0.5 * strength
    gy = (np.roll(h, -1, axis=0) - np.roll(h, 1, axis=0)) * 0.5 * strength
    # OpenGL +Y up tangent normal
    nx = -gx
    ny = gy
    nz = np.ones_like(h, dtype=np.float32)
    inv = 1.0 / np.sqrt(nx * nx + ny * ny + nz * nz + 1e-6)
    out = np.zeros((h.shape[0], h.shape[1], 4), dtype=np.uint8)
    out[..., 0] = np.clip((nx * inv * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    out[..., 1] = np.clip((ny * inv * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    out[..., 2] = np.clip((nz * inv * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    out[..., 3] = 255
    return out


def make_arm(ao: np.ndarray, rough: np.ndarray, metal: np.ndarray) -> np.ndarray:
    arm = np.zeros((ao.shape[0], ao.shape[1], 4), dtype=np.uint8)
    arm[..., 0] = np.clip(ao * 255.0, 0, 255).astype(np.uint8)
    arm[..., 1] = np.clip(rough * 255.0, 0, 255).astype(np.uint8)
    arm[..., 2] = np.clip(metal * 255.0, 0, 255).astype(np.uint8)
    arm[..., 3] = 255
    return arm


def build_mip_chain(arr: np.ndarray, is_normal: bool = False) -> list[np.ndarray]:
    mips = [arr]
    cur = arr
    h, w = cur.shape[:2]
    while h > 1 or w > 1:
        nh, nw = max(1, h // 2), max(1, w // 2)
        im = Image.fromarray(cur, mode="RGBA").resize((nw, nh), Image.Resampling.LANCZOS)
        nxt = np.array(im, dtype=np.uint8)
        if is_normal:
            v = nxt[..., :3].astype(np.float32) / 127.5 - 1.0
            ln = np.sqrt(np.sum(v * v, axis=-1, keepdims=True) + 1e-6)
            v /= ln
            nxt[..., :3] = np.clip((v * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
        mips.append(nxt)
        cur = nxt
        h, w = nh, nw
    return mips


def bake_human_skin() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Subtle dermal pores, fine micro-lines & warm neutral-white capillary detail."""
    pores = periodic_bandpass(SIZE, 4101, 24.0, 120.0)
    micro_lines = periodic_bandpass(SIZE, 4102, 8.0, 38.0, aniso_x=1.4, aniso_y=0.7)
    mottle = periodic_bandpass(SIZE, 4103, 2.0, 10.0)

    # Neutral light tint (so it multiplies cleanly over ANY character's melanin base_color!)
    h = np.clip(0.55 * pores + 0.30 * micro_lines + 0.15 * mottle, 0.0, 1.0)
    r = np.clip(0.95 + 0.04 * mottle - 0.03 * (1.0 - pores), 0.86, 1.0)
    g = np.clip(0.93 + 0.02 * mottle - 0.04 * (1.0 - pores), 0.84, 0.99)
    b = np.clip(0.92 + 0.01 * mottle - 0.04 * (1.0 - pores), 0.82, 0.98)

    diff = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    diff[..., 0] = (r * 255.0).astype(np.uint8)
    diff[..., 1] = (g * 255.0).astype(np.uint8)
    diff[..., 2] = (b * 255.0).astype(np.uint8)
    diff[..., 3] = 255

    nrm = height_to_normal_gl(h, strength=1.85)
    ao = np.clip(0.88 + 0.12 * h, 0.80, 1.0)
    rough = np.clip(0.45 + 0.14 * (1.0 - pores) + 0.05 * mottle, 0.40, 0.64)
    metal = np.zeros_like(ao)
    return diff, nrm, make_arm(ao, rough, metal)


def bake_hair_strands() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Fine combed vertical hair-strand bundles with natural sheen roughness variation."""
    fine_strands = periodic_bandpass(SIZE, 4201, 45.0, 220.0, aniso_x=0.14, aniso_y=1.0)
    locks = periodic_bandpass(SIZE, 4202, 8.0, 42.0, aniso_x=0.18, aniso_y=1.0)
    shimmer = periodic_bandpass(SIZE, 4203, 3.0, 14.0, aniso_x=1.0, aniso_y=0.35)

    h = np.clip(0.58 * fine_strands + 0.34 * locks + 0.08 * shimmer, 0.0, 1.0)
    lum = np.clip(0.76 + 0.24 * h, 0.65, 1.0)
    diff = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    diff[..., 0] = (lum * 255.0).astype(np.uint8)
    diff[..., 1] = (lum * 0.98 * 255.0).astype(np.uint8)
    diff[..., 2] = (lum * 0.96 * 255.0).astype(np.uint8)
    diff[..., 3] = 255

    nrm = height_to_normal_gl(h, strength=4.6)
    ao = np.clip(0.62 + 0.38 * h, 0.55, 1.0)
    rough = np.clip(0.34 + 0.22 * (1.0 - fine_strands) + 0.08 * (1.0 - shimmer), 0.30, 0.62)
    metal = np.full_like(ao, 0.04)
    return diff, nrm, make_arm(ao, rough, metal)


def bake_wool_tweed() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Parisian herringbone wool-tweed coat weave with soft yarn slubs & deep fabric AO."""
    y = np.arange(SIZE, dtype=np.float32)[:, None]
    x = np.arange(SIZE, dtype=np.float32)[None, :]
    # Classic herringbone chevron twill (period 32 px columns alternating +/-45 deg weave)
    col = ((x / 16.0).astype(np.int32)) % 2
    diag = np.where(col == 0, x + y, -x + y)
    twill = 0.5 + 0.5 * np.sin(diag * (2.0 * np.pi / 8.0))
    warp = 0.5 + 0.5 * np.sin(x * (2.0 * np.pi / 4.0))
    weft = 0.5 + 0.5 * np.sin(y * (2.0 * np.pi / 4.0))
    slub = periodic_bandpass(SIZE, 4301, 14.0, 72.0)
    fleck = periodic_bandpass(SIZE, 4302, 40.0, 140.0)

    h = np.clip(0.46 * twill + 0.20 * warp + 0.14 * weft + 0.20 * slub, 0.0, 1.0)
    # Neutral warm woven base so ANY coat dye color (crimson, charcoal, camel, olive) stays vibrant!
    shade = np.clip(0.76 + 0.20 * h + 0.06 * (fleck - 0.5), 0.64, 1.0)
    diff = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    diff[..., 0] = (shade * 255.0).astype(np.uint8)
    diff[..., 1] = (shade * 0.99 * 255.0).astype(np.uint8)
    diff[..., 2] = (shade * 0.97 * 255.0).astype(np.uint8)
    diff[..., 3] = 255

    nrm = height_to_normal_gl(h, strength=5.4)
    ao = np.clip(0.64 + 0.36 * h, 0.58, 1.0)
    rough = np.clip(0.78 + 0.16 * (1.0 - h), 0.74, 0.95)
    metal = np.zeros_like(ao)
    return diff, nrm, make_arm(ao, rough, metal)


def main() -> None:
    specs = [
        ("person-human-skin", bake_human_skin),
        ("person-hair-strands", bake_hair_strands),
        ("person-wool-tweed", bake_wool_tweed),
    ]
    jobs: list[dict] = []
    for name, fn in specs:
        print(f"Baking 1024x1024 character PBR triplet: {name}...", flush=True)
        diff, nrm, arm = fn()
        jobs.extend(
            [
                {
                    "format": "bc7-srgb",
                    "levels": build_mip_chain(diff, is_normal=False),
                    "output": SURFACES_DIR / f"{name}-Diffuse.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v34 Character 1K PBR Baker",
                },
                {
                    "format": "bc5-unorm",
                    "levels": build_mip_chain(nrm, is_normal=True),
                    "output": SURFACES_DIR / f"{name}-nor_gl.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v34 Character 1K PBR Baker",
                },
                {
                    "format": "bc7-unorm",
                    "levels": build_mip_chain(arm, is_normal=False),
                    "output": SURFACES_DIR / f"{name}-arm.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v34 Character 1K PBR Baker",
                },
            ]
        )

    ktx2_io.batch_encode_raw_mips(jobs, zstd_level=11)
    total_mb = 0.0
    for j in jobs:
        p = Path(j["output"])
        info = ktx2_io.read_ktx2(p)
        mb = p.stat().st_size / (1024.0 * 1024.0)
        total_mb += mb
        print(f"  -> {p.name:42s} {info.width}x{info.height} ({mb:.2f} MiB)", flush=True)
    print(f"BAKE_V34_CHAR_PBR_OK count={len(jobs)} total_mib={total_mb:.2f}", flush=True)


if __name__ == "__main__":
    main()
