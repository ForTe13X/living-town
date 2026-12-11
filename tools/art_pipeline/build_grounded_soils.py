"""Build original loam and bark materials for the v102 ground renderer.

Install the NumPy and zstandard dependencies of build_ground_soils.py.
    python tools/art_pipeline/build_grounded_soils.py assets/kits/surfaces
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, material_levels, noise, write_ktx2


LOAM_PERIOD = 6.25
BARK_PERIOD = 3.7


def blend_colour(colour, area, layer, coverage):
    colour[area] += (layer - colour[area]) * coverage[..., None]


def cover(rim, feather):
    weight = np.clip(rim / feather, 0, 1)
    return weight * weight * (3 - 2 * weight)


def sediment_noise(rng, waves):
    # Offset each periodic layer so their lattice transitions have no common seam.
    layer = noise(rng, waves)
    return np.roll(layer, rng.integers(0, SIZE, size=2), axis=(0, 1))


def loam():
    rng = np.random.default_rng(0x9241A5C2)
    # The wetter fraction lies among dry, lighter sand and fine aggregate.
    sediment = (
        0.55 * sediment_noise(rng, 7) + 0.29 * sediment_noise(rng, 17)
        + 0.16 * sediment_noise(rng, 37)
    )
    damp = cover(0.62 - sediment, 0.31)
    aggregate = (
        0.54 * sediment_noise(rng, 57) + 0.29 * sediment_noise(rng, 113)
        + 0.17 * sediment_noise(rng, 213)
    )
    packed = cover(aggregate - 0.30, 0.38)
    grains = sediment_noise(rng, 317) - 0.5
    height = 0.021 * sediment + 0.013 * packed + 0.004 * grains
    colour = np.array([153, 143, 131], dtype=np.float32) + (
        (1 - damp)[..., None] * np.array([26, 22, 18], dtype=np.float32)
        + (packed * 28 + grains * 19 - 18)[..., None]
    )
    roughness = 0.94 - damp * 0.16 + grains * 0.039

    for _ in range(5200):
        centre = rng.uniform(0, SIZE, size=2)
        x, y = centre.astype(int)
        # Gravel drifts collect in the wash rather than overprinting every clod.
        stone = rng.random() < 0.035 + 0.30 * cover(sediment[y, x] - 0.47, 0.22)
        radius = rng.uniform(0.014, 0.067) if stone else rng.uniform(0.013, 0.087)
        if not stone and damp[y, x] > 0.88 and rng.random() < 0.65:
            continue
        width = radius * rng.uniform(0.53, 0.92)
        area, u, v = local_patch(centre, rng.uniform(0, np.pi),
                                 radius * SIZE / LOAM_PERIOD, width * SIZE / LOAM_PERIOD)
        angle = np.arctan2(v, u)
        phase = rng.uniform(0, 2 * np.pi)
        radius_at_angle = 0.86 + 0.08 * np.sin(3 * angle + phase) + 0.05 * np.cos(5 * angle)
        rim = radius_at_angle - (np.abs(u) ** 2.6 + np.abs(v) ** 2.6) ** (1 / 2.6)
        coverage = cover(rim, 0.29 if stone else 0.52)
        relief = (0.44 + 0.56 * cover(rim, 0.8)) * coverage
        height[area] += relief * radius * rng.uniform(0.15, 0.33)
        if stone:
            tone = rng.uniform(159, 211) + 7 * u - 4 * v
            hue = rng.uniform(-6, 13)
            layer = tone[..., None] + np.array([hue, 0, -8], dtype=np.float32)
            blend_colour(colour, area, layer, coverage * 0.91)
            roughness[area] += (rng.uniform(0.74, 0.92) - roughness[area]) * coverage
        else:
            colour[area] += (coverage * rng.uniform(3, 19))[..., None]

    return height, colour, roughness


def bark():
    rng = np.random.default_rng(0xC161E62D)
    litter = (
        0.51 * sediment_noise(rng, 12) + 0.33 * sediment_noise(rng, 41)
        + 0.16 * sediment_noise(rng, 97)
    )
    fines = sediment_noise(rng, 217)
    height = 0.009 * litter + 0.004 * fines
    colour = np.array([92, 82, 70], dtype=np.float32) + (44 * litter + 20 * fines)[..., None]
    roughness = 0.82 + 0.15 * litter

    # The shallow bed of fines supports angular chips with separate grain.
    # Broad weathered strips leave gaps where the decayed compost stays visible.
    for count, half_lengths in [(4100, (0.012, 0.040)), (1050, (0.045, 0.125))]:
        for _ in range(count):
            centre = rng.uniform(0, SIZE, size=2)
            length = rng.uniform(*half_lengths)
            width = length * rng.uniform(0.16, 0.57)
            area, u, v = local_patch(centre, rng.uniform(0, np.pi),
                                     length * SIZE / BARK_PERIOD, width * SIZE / BARK_PERIOD)
            bent = v + rng.uniform(-0.18, 0.18) * np.sin(u * 2.7)
            tip = np.abs(u) + bent * rng.uniform(-0.23, 0.23) + 0.08 * np.cos(11 * bent)
            side = np.abs(bent) + 0.33 * u**2 + 0.07 * np.sin(10 * u)
            rim = 1.0 - np.maximum(tip, side)
            coverage = cover(rim, 0.30)
            grain = np.sin(bent * rng.uniform(9, 20) + 0.50 * np.sin(7 * u))
            split_face = cover(0.18 + 0.34 * u - bent, 0.39) * rng.random()
            rise = np.maximum(0, 0.40 + 0.48 * rim + 0.14 * bent + 0.052 * grain)
            chip_height = 0.008 + coverage * rise * min(0.022, length * 0.45)
            visible = cover(chip_height - height[area], 0.003) * coverage
            height[area] += np.maximum(0, chip_height - height[area]) * coverage
            tone = rng.uniform(108, 158) + 12 * split_face + 4.8 * grain
            warm = rng.uniform(2, 15)
            layer = tone[..., None] + np.array([warm, -1, -8 - warm * 0.36], dtype=np.float32)
            blend_colour(colour, area, layer, visible * 0.96)
            roughness[area] += (rng.uniform(0.76, 0.97) - roughness[area]) * visible

    return height, colour, roughness


def build(output, preview_dir):
    output.mkdir(parents=True, exist_ok=True)
    for name, period, albedo_mean, generate in (
        ("grounded-loam", LOAM_PERIOD, 181.0, loam),
        ("grounded-bark", BARK_PERIOD, 169.0, bark),
    ):
        channels = material_levels(*generate(), period, albedo_mean=albedo_mean)
        for channel, levels in channels.items():
            path = output / f"{name}-{channel}.ktx2"
            write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab layered ground")
            print(f"{path.name}  {path.stat().st_size:,} bytes  {len(levels)} levels")
            if preview_dir:
                from PIL import Image

                preview_dir.mkdir(parents=True, exist_ok=True)
                Image.fromarray(levels[0]).save(preview_dir / f"{path.stem}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
