"""v32 Seamless 1024x1024 BC7/BC5 + Zstd PBR Triplet Baker for Alpine Nature & Nuclear Concrete.

Eliminates every smooth untextured clay surface caught by user visual audit on v31 by baking
4 physically calibrated, seamlessly tileable 1024x1024 PBR texture triplets (Diffuse + nor_gl + arm)
under `assets/kits/surfaces/`:
  1. `alpine-granite-cliff-{Diffuse,nor_gl,arm}.ktx2`
  2. `alpine-neve-snow-{Diffuse,nor_gl,arm}.ktx2`
  3. `alpine-conifer-needles-{Diffuse,nor_gl,arm}.ktx2`
  4. `weathered-formwork-concrete-{Diffuse,nor_gl,arm}.ktx2`

Uses periodic Fourier/trigonometric multi-octave FBM so every texture tiles 100% seamlessly
with zero edge seams, crisp tangent-space BC5 normals, and calibrated linear ARM maps.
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


def periodic_fbm(
    size: int,
    seed: int,
    octaves: list[tuple[int, int, float]],
    ridged: bool = False,
) -> np.ndarray:
    """Fast vectorized seamlessly tileable multi-octave 2D noise in [0, 1]."""
    rng = np.random.default_rng(seed)
    y = np.linspace(0.0, 2.0 * np.pi, size, endpoint=False, dtype=np.float32)[:, None]
    x = np.linspace(0.0, 2.0 * np.pi, size, endpoint=False, dtype=np.float32)[None, :]
    acc = np.zeros((size, size), dtype=np.float32)
    w_sum = 0.0
    for fx, fy, amp in octaves:
        # Superpose 3 randomly rotated periodic harmonics per octave for rich organic grain
        for _ in range(3):
            kx = int(rng.integers(max(1, fx // 2), fx + 1)) * int(rng.choice([-1, 1]))
            ky = int(rng.integers(max(1, fy // 2), fy + 1)) * int(rng.choice([-1, 1]))
            ph = float(rng.uniform(0.0, 2.0 * np.pi))
            val = np.sin(kx * x + ky * y + ph)
            if ridged:
                val = 1.0 - np.abs(val)
                val = val * val
            else:
                val = 0.5 + 0.5 * val
            acc += val * (amp / 3.0)
        w_sum += amp
    acc /= max(1e-6, w_sum)
    lo, hi = float(acc.min()), float(acc.max())
    return (acc - lo) / max(1e-6, hi - lo)


def periodic_fine_grain(size: int, seed: int, sigma_px: float = 1.2) -> np.ndarray:
    """High-frequency seamless isotropic mineral/snow/concrete micro-grain via FFT filter."""
    rng = np.random.default_rng(seed)
    white = rng.standard_normal((size, size)).astype(np.float32)
    f = np.fft.rfft2(white)
    fy = np.fft.fftfreq(size)[:, None]
    fx = np.fft.rfftfreq(size)[None, :]
    r2 = fx * fx + fy * fy
    # Bandpass around fine stone/needle/aggregate frequencies
    kernel = np.exp(-r2 * (sigma_px * 6.0) ** 2) * (1.0 - np.exp(-r2 * 1200.0))
    out = np.fft.irfft2(f * kernel, s=(size, size)).astype(np.float32)
    lo, hi = float(out.min()), float(out.max())
    return (out - lo) / max(1e-6, hi - lo)


def height_to_normal_gl(height: np.ndarray, strength: float) -> np.ndarray:
    """Convert periodic height field in [0, 1] to OpenGL tangent-space RGBA uint8 normal map."""
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * 0.5 * strength
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * 0.5 * strength
    nx = -dx
    ny = dy  # OpenGL +Y up normal convention (`nor_gl`)
    nz = np.ones_like(height)
    inv_len = 1.0 / np.sqrt(nx * nx + ny * ny + nz * nz + 1e-8)
    nx *= inv_len
    ny *= inv_len
    nz *= inv_len
    rgba = np.zeros((height.shape[0], height.shape[1], 4), dtype=np.uint8)
    rgba[..., 0] = np.clip((nx * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 1] = np.clip((ny * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 2] = np.clip((nz * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 3] = 255
    return rgba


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


def make_arm(ao: np.ndarray, rough: np.ndarray, metal: np.ndarray) -> np.ndarray:
    arm = np.zeros((ao.shape[0], ao.shape[1], 4), dtype=np.uint8)
    arm[..., 0] = np.clip(ao * 255.0, 0, 255).astype(np.uint8)
    arm[..., 1] = np.clip(rough * 255.0, 0, 255).astype(np.uint8)
    arm[..., 2] = np.clip(metal * 255.0, 0, 255).astype(np.uint8)
    arm[..., 3] = 255
    return arm


def bake_alpine_granite_cliff() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Fractured alpine granite strata with crevices, quartz speckles, mineral veins & lichen."""
    strata = periodic_fbm(SIZE, 3101, [(3, 9, 0.45), (6, 18, 0.32), (14, 34, 0.23)], ridged=True)
    cracks = periodic_fbm(SIZE, 3102, [(5, 5, 0.40), (12, 11, 0.35), (24, 24, 0.25)], ridged=True)
    grain = periodic_fine_grain(SIZE, 3103, sigma_px=1.0)
    lichen = periodic_fbm(SIZE, 3104, [(4, 4, 0.50), (10, 10, 0.50)], ridged=False)

    fissure = np.clip((cracks - 0.62) * 3.8, 0.0, 1.0)
    height = np.clip(strata * 0.52 + grain * 0.30 - fissure * 0.48 + 0.22, 0.0, 1.0)

    # Neutral high-detail granite albedo so vertex-color tinting (snow/cliff/moss) modulates cleanly!
    base = 0.58 + 0.26 * strata + 0.14 * (grain - 0.5) - 0.36 * fissure
    r = base * 1.01
    g = base * 1.00
    b = base * 1.02

    # Crisp quartz crystal micro-flecks & subtle alpine ochre-olive lichen in sheltered ledges
    quartz = (grain > 0.84).astype(np.float32) * 0.18
    moss_mask = np.clip((lichen - 0.68) * 3.2, 0.0, 1.0) * (1.0 - fissure) * 0.26
    r = np.clip(r + quartz - moss_mask * 0.12, 0.08, 0.96)
    g = np.clip(g + quartz + moss_mask * 0.06, 0.08, 0.96)
    b = np.clip(b + quartz - moss_mask * 0.16, 0.08, 0.96)

    diff = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    diff[..., 0] = (r * 255).astype(np.uint8)
    diff[..., 1] = (g * 255).astype(np.uint8)
    diff[..., 2] = (b * 255).astype(np.uint8)
    diff[..., 3] = 255

    nrm = height_to_normal_gl(height, strength=22.0)
    ao = np.clip(0.95 - fissure * 0.55 - (1.0 - strata) * 0.18, 0.25, 1.0)
    rough = np.clip(0.86 - quartz * 1.2 + fissure * 0.10, 0.45, 0.98)
    metal = np.full((SIZE, SIZE), 0.03, dtype=np.float32)
    return diff, nrm, make_arm(ao, rough, metal)


def bake_alpine_neve_snow() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Wind-carved alpine sastrugi snowdrifts with blue ice-shadow micro-crevices & crystal glint."""
    sastrugi = periodic_fbm(SIZE, 3201, [(2, 7, 0.52), (5, 16, 0.30), (11, 28, 0.18)], ridged=False)
    crust = periodic_fbm(SIZE, 3202, [(6, 6, 0.5), (16, 16, 0.5)], ridged=True)
    sparkle = periodic_fine_grain(SIZE, 3203, sigma_px=0.65)
    height = np.clip(sastrugi * 0.65 + crust * 0.20 + sparkle * 0.15, 0.0, 1.0)

    hollow = np.clip(1.0 - sastrugi, 0.0, 1.0)
    r = np.clip(0.93 - hollow * 0.15 + (sparkle - 0.5) * 0.08, 0.70, 0.99)
    g = np.clip(0.95 - hollow * 0.10 + (sparkle - 0.5) * 0.07, 0.75, 0.99)
    b = np.clip(0.99 - hollow * 0.04 + (sparkle - 0.5) * 0.05, 0.84, 1.00)

    diff = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    diff[..., 0] = (r * 255).astype(np.uint8)
    diff[..., 1] = (g * 255).astype(np.uint8)
    diff[..., 2] = (b * 255).astype(np.uint8)
    diff[..., 3] = 255

    nrm = height_to_normal_gl(height, strength=14.0)
    glint = (sparkle > 0.86).astype(np.float32)
    ao = np.clip(0.98 - hollow * 0.18, 0.72, 1.0)
    rough = np.clip(0.68 - glint * 0.44 + hollow * 0.12, 0.20, 0.92)
    metal = np.full((SIZE, SIZE), 0.02, dtype=np.float32)
    return diff, nrm, make_arm(ao, rough, metal)


def bake_alpine_conifer_needles() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Layered alpine conifer needle fans with twig ribs & deep foliage ambient occlusion."""
    boughs = periodic_fbm(SIZE, 3301, [(6, 10, 0.45), (14, 22, 0.35), (28, 42, 0.20)], ridged=True)
    needles = periodic_fine_grain(SIZE, 3302, sigma_px=0.55)
    # Directional downward-drooping needle striations
    y = np.linspace(0.0, 2.0 * np.pi, SIZE, endpoint=False, dtype=np.float32)[:, None]
    x = np.linspace(0.0, 2.0 * np.pi, SIZE, endpoint=False, dtype=np.float32)[None, :]
    fan = 0.5 + 0.5 * np.sin(36.0 * x + 6.0 * np.sin(8.0 * y) + 12.0 * boughs)
    height = np.clip(boughs * 0.45 + fan * 0.30 + needles * 0.25, 0.0, 1.0)

    # Neutral bright value modulation so vertex colors cleanly tint spruce green OR golden larch!
    shade = np.clip(0.42 + 0.46 * height + (needles - 0.5) * 0.22, 0.16, 0.98)
    diff = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    diff[..., 0] = (np.clip(shade * 0.98, 0.0, 1.0) * 255).astype(np.uint8)
    diff[..., 1] = (np.clip(shade * 1.02, 0.0, 1.0) * 255).astype(np.uint8)
    diff[..., 2] = (np.clip(shade * 0.94, 0.0, 1.0) * 255).astype(np.uint8)
    diff[..., 3] = 255

    nrm = height_to_normal_gl(height, strength=26.0)
    ao = np.clip(0.32 + 0.68 * height, 0.22, 1.0)
    rough = np.clip(0.86 - fan * 0.16, 0.62, 0.96)
    metal = np.full((SIZE, SIZE), 0.01, dtype=np.float32)
    return diff, nrm, make_arm(ao, rough, metal)


def bake_weathered_formwork_concrete() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """ASME slip-formed nuclear cooling-tower concrete with lift joints, tie-holes & rain streaks."""
    agg = periodic_fine_grain(SIZE, 3401, sigma_px=0.95)
    mottle = periodic_fbm(SIZE, 3402, [(3, 3, 0.45), (8, 8, 0.35), (18, 18, 0.20)], ridged=False)
    streaks = periodic_fbm(SIZE, 3403, [(18, 2, 0.60), (36, 4, 0.40)], ridged=False)

    # Slip-formwork horizontal pour lift lines every 128 px + vertical seams every 256 px
    yy = np.arange(SIZE)[:, None]
    xx = np.arange(SIZE)[None, :]
    h_joint = ((yy % 128) < 4).astype(np.float32)
    v_joint = ((xx % 256) < 3).astype(np.float32)
    joints = np.maximum(h_joint, v_joint * 0.7)

    # Tie-rod cone dimples centered inside each formwork panel
    dy = ((yy % 128) - 64).astype(np.float32)
    dx = ((xx % 128) - 64).astype(np.float32)
    tie_holes = (dx * dx + dy * dy < 36.0).astype(np.float32)

    height = np.clip(0.62 + (agg - 0.5) * 0.28 + (mottle - 0.5) * 0.16 - joints * 0.34 - tie_holes * 0.42, 0.0, 1.0)
    stain = np.clip((streaks - 0.55) * 1.4, 0.0, 1.0) * 0.14
    lum = np.clip(0.70 + (mottle - 0.5) * 0.14 + (agg - 0.5) * 0.12 - joints * 0.18 - tie_holes * 0.22 - stain, 0.28, 0.90)

    diff = np.zeros((SIZE, SIZE, 4), dtype=np.uint8)
    diff[..., 0] = (np.clip(lum * 1.01, 0.0, 1.0) * 255).astype(np.uint8)
    diff[..., 1] = (np.clip(lum * 1.00, 0.0, 1.0) * 255).astype(np.uint8)
    diff[..., 2] = (np.clip(lum * 0.96, 0.0, 1.0) * 255).astype(np.uint8)
    diff[..., 3] = 255

    nrm = height_to_normal_gl(height, strength=18.0)
    ao = np.clip(0.95 - joints * 0.38 - tie_holes * 0.45 - stain * 0.8, 0.35, 1.0)
    rough = np.clip(0.84 - stain * 0.6 + (agg - 0.5) * 0.14, 0.58, 0.96)
    metal = np.full((SIZE, SIZE), 0.03, dtype=np.float32)
    return diff, nrm, make_arm(ao, rough, metal)


def main() -> None:
    specs = [
        ("alpine-granite-cliff", bake_alpine_granite_cliff),
        ("alpine-neve-snow", bake_alpine_neve_snow),
        ("alpine-conifer-needles", bake_alpine_conifer_needles),
        ("weathered-formwork-concrete", bake_weathered_formwork_concrete),
    ]
    jobs: list[dict] = []
    for name, fn in specs:
        print(f"Generating 1024x1024 seamless PBR triplet: {name}...", flush=True)
        diff, nrm, arm = fn()
        jobs.extend(
            [
                {
                    "format": "bc7-srgb",
                    "levels": build_mip_chain(diff, is_normal=False),
                    "output": SURFACES_DIR / f"{name}-Diffuse.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v32 Alpine & Industrial 1K PBR Baker",
                },
                {
                    "format": "bc5-unorm",
                    "levels": build_mip_chain(nrm, is_normal=True),
                    "output": SURFACES_DIR / f"{name}-nor_gl.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v32 Alpine & Industrial 1K PBR Baker",
                },
                {
                    "format": "bc7-unorm",
                    "levels": build_mip_chain(arm, is_normal=False),
                    "output": SURFACES_DIR / f"{name}-arm.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v32 Alpine & Industrial 1K PBR Baker",
                },
            ]
        )

    ktx2_io.batch_encode_raw_mips(jobs, zstd_level=11)
    total_kb = 0.0
    for j in jobs:
        out_p = Path(j["output"])
        info = ktx2_io.read_ktx2(out_p)
        assert info.width == SIZE and info.height == SIZE, f"bad dims on {out_p}"
        sz_kb = out_p.stat().st_size / 1024.0
        total_kb += sz_kb
        print(f"  -> {out_p.name:42s} {info.width}x{info.height} ({sz_kb:6.1f} KB)", flush=True)
    print(f"BAKE_V32_PBR_OK count={len(jobs)} total_mb={total_kb / 1024.0:.2f}", flush=True)


if __name__ == "__main__":
    main()
