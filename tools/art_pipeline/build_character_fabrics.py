"""Build the original repeatable garment materials.

Requires NumPy and zstandard. Pillow is only needed for optional previews.
    python tools/art_pipeline/build_character_fabrics.py assets/kits/surfaces
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import (
    SIZE,
    halve,
    linear_to_srgb,
    noise,
    rgba,
    seams,
    srgb_to_linear,
    write_ktx2,
)


def shifted(field, rng):
    return np.roll(field, rng.integers(0, SIZE, size=2), axis=(0, 1))


def dye(rng, waves):
    """Fine changes in yarn colour plus the broader mottling of a dye lot."""
    broad = shifted(noise(rng, waves), rng)
    fine = shifted(noise(rng, 3 * waves), rng)
    return 0.52 * broad + 0.48 * fine - 0.5


def coordinates(threads_x, threads_y):
    fraction = (np.arange(SIZE, dtype=np.float32) + 0.5) / SIZE
    return fraction[None, :] * threads_x, fraction[:, None] * threads_y


def crossing(x, y, warp_on_top, warp_crown, weft_crown):
    """Flatten the covered thread at a crossing and keep its top strand round."""
    warp = np.abs(np.sin(np.pi * x)) ** warp_crown
    weft = np.abs(np.sin(np.pi * y)) ** weft_crown
    return np.where(warp_on_top, np.maximum(warp, 0.50 * weft), np.maximum(0.50 * warp, weft))


def work_twill():
    rng = np.random.default_rng(0x78A23BC1)
    # A two-over-one crossing advances down the fabric to form the diagonal.
    x, y = coordinates(192, 192)
    warp_on_top = (np.floor(x) + np.floor(y)) % 3 != 0
    rib = 0.5 + 0.5 * np.cos(2 * np.pi * (x + y) / 3)
    thread = crossing(x, y, warp_on_top, 1.8, 2.2)
    mottling = dye(rng, 10)
    pigment = 0.921 + 0.091 * mottling + 0.048 * thread + 0.018 * rib
    hue = np.array([0.006, 0.001, -0.007], dtype=np.float32)
    height = 0.00025 * thread + 0.00018 * rib + 0.00030 * mottling
    roughness = 0.86 + 0.061 * thread + 0.053 * mottling
    occlusion = 0.94 + 0.06 * thread
    return height, pigment[..., None] + hue, roughness, occlusion


def work_denim():
    rng = np.random.default_rng(0xB704648F)
    x, y = coordinates(176, 176)
    # Long warp floats leave pale weft visible every fourth crossing.
    warp_on_top = (np.floor(x) - np.floor(y)) % 4 != 0
    thread = crossing(x, y, warp_on_top, 1.9, 2.6)
    weft = np.abs(np.sin(np.pi * y)) ** 2 * np.where(warp_on_top, 0.21, 1.0)
    stripe = 0.5 + 0.5 * np.cos(2 * np.pi * (x - y) / 4)
    fading = dye(rng, 7)
    pigment = 0.887 + 0.137 * fading + 0.083 * weft + 0.019 * thread
    hue = np.array([-0.003, 0.002, 0.006], dtype=np.float32)
    height = 0.00031 * thread + 0.00021 * stripe + 0.00037 * fading
    roughness = 0.83 + 0.066 * thread + 0.09 * fading
    occlusion = 0.929 + 0.070 * thread
    return height, pigment[..., None] + hue, roughness, occlusion


def everyday_knit():
    rng = np.random.default_rng(0x795B04A2)
    x, y = coordinates(104, 128)
    u = x % 1 - 0.5
    v = y % 1
    # Both sides of the interlocked loop broaden up the row, then curve inward.
    width = 0.10 + 0.23 * np.sin(np.pi * v) ** 0.8
    distance = np.abs(u) - width
    loop = np.maximum(0, 1.0 - (distance / 0.155) ** 2)
    loop *= 0.65 + 0.35 * np.sin(np.pi * v)
    speck = shifted(noise(rng, 213), rng) - 0.5
    heather = dye(rng, 22)
    pigment = 0.90 + 0.12 * heather + 0.057 * loop + 0.037 * speck
    hue = np.array([0.004, 0.001, -0.004], dtype=np.float32)
    height = 0.0007 * loop + 0.00018 * speck + 0.00037 * heather
    roughness = 0.93 + 0.033 * loop + 0.030 * speck
    occlusion = 0.915 + 0.084 * loop
    return height, pigment[..., None] + hue, roughness, occlusion


def clinic_scrub():
    rng = np.random.default_rng(0x0FC53394)
    # Tight plain weave with thinner weft gives a slight poplin-style rib.
    x, y = coordinates(240, 184)
    warp_on_top = (np.floor(x) + np.floor(y)) % 2 == 0
    filament = crossing(x, y, warp_on_top, 1.5, 3.7)
    tint = dye(rng, 16)
    pigment = 0.938 + 0.037 * filament + 0.068 * tint
    hue = np.array([0.000, 0.002, -0.001], dtype=np.float32)
    height = 0.00017 * filament + 0.00022 * tint
    roughness = 0.77 + 0.056 * filament + 0.043 * tint
    occlusion = 0.963 + 0.037 * filament
    return height, pigment[..., None] + hue, roughness, occlusion


def boot_leather():
    rng = np.random.default_rng(0xBAF83850)
    channels = shifted(seams(rng, 83), rng)
    fine = shifted(noise(rng, 249), rng)
    wearing = dye(rng, 17)
    polished = np.clip(0.58 + wearing * 1.65, 0.15, 0.93)
    grain = channels * (1.0 - 0.65 * polished)
    pigment = 0.913 + 0.106 * wearing + 0.041 * fine - 0.07 * grain
    hue = np.array([0.008, 0.002, -0.010], dtype=np.float32)
    height = 0.00012 * fine - 0.0010 * grain + 0.00045 * wearing
    roughness = 0.68 - 0.265 * polished + 0.18 * grain
    occlusion = 0.988 - 0.10 * grain
    return height, pigment[..., None] + hue, roughness, occlusion


FABRICS = (
    ("work-twill", 0.36, work_twill),
    ("work-denim", 0.34, work_denim),
    ("everyday-knit", 0.28, everyday_knit),
    ("clinic-scrub", 0.26, clinic_scrub),
    ("boot-leather", 0.25, boot_leather),
)


def material_levels(maps, period):
    height, pigment, roughness, occlusion = maps
    linear_color = srgb_to_linear(np.clip(pigment, 0.0, 1.0))
    channels = {"Diffuse": [], "nor_gl": [], "arm": []}
    while True:
        gradient_scale = height.shape[0] / (2 * period)
        dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * gradient_scale
        dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * gradient_scale
        normal = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
        normal /= np.linalg.norm(normal, axis=2, keepdims=True)
        arm = np.stack((occlusion, roughness, np.zeros_like(roughness)), axis=2)
        channels["Diffuse"].append(rgba(linear_to_srgb(linear_color)))
        channels["nor_gl"].append(rgba(0.5 + 0.5 * normal))
        channels["arm"].append(rgba(arm))
        if height.shape[0] == 1:
            return channels
        height, linear_color, roughness, occlusion = (
            halve(values) for values in (height, linear_color, roughness, occlusion)
        )


def build(output, preview_dir):
    output.mkdir(parents=True, exist_ok=True)
    if preview_dir:
        from PIL import Image

        preview_dir.mkdir(parents=True, exist_ok=True)
    for name, period, generate in FABRICS:
        for channel, levels in material_levels(generate(), period).items():
            path = output / f"person-{name}-{channel}.ktx2"
            write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab garment materials")
            print(f"{path.name}  {path.stat().st_size:,} bytes  {len(levels)} levels")
            if preview_dir:
                Image.fromarray(levels[0]).save(preview_dir / f"{path.stem}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
