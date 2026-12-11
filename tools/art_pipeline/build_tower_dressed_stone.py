"""Bake original dressed limestone for architectural trim at a 1.25 m repeat.

Requires NumPy and zstandard. Pillow is needed only for optional previews.
Run: python tools/art_pipeline/build_tower_dressed_stone.py assets/kits/surfaces
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, material_levels, noise, write_ktx2


PERIOD = 1.25


def dressed_limestone():
    rng = np.random.default_rng(2026120520)
    pixels_per_metre = SIZE / PERIOD

    def field(waves):
        phase = rng.integers(0, SIZE, size=2)
        return np.roll(noise(rng, waves), phase, axis=(0, 1)) - 0.5

    mineral = 0.53 * field(5) + 0.31 * field(8) + 0.16 * field(15)
    chalk, grit, powder = field(36), field(122), field(207)
    pigment = 24.0 * mineral + 7.0 * chalk + 5.1 * grit + 3.7 * powder
    height = 0.00064 * mineral + 0.00038 * chalk + 0.00034 * grit + 0.00024 * powder
    roughness = 0.787 + 0.035 * mineral + 0.063 * chalk + 0.043 * grit + 0.018 * powder

    # Broken, near-horizontal tooling leaves short marks inside the dressed field.
    for _ in range(650):
        reach = rng.uniform(0.009, 0.044) * pixels_per_metre
        area, u, v = local_patch(
            rng.uniform(0.0, SIZE, size=2), rng.uniform(-0.19, 0.19),
            reach, reach * rng.uniform(0.075, 0.19),
        )
        stroke = np.maximum(0.0, 1.0 - u * u - (v + 0.14 * u * u) ** 2) ** 2
        depth = rng.uniform(0.00006, 0.00021)
        height[area] -= depth * stroke
        pigment[area] -= rng.uniform(0.4, 2.2) * stroke
        roughness[area] += rng.uniform(0.006, 0.029) * stroke

    # Shallow pores and pale mineral fines break the tool strokes at close range.
    for _ in range(1600):
        grain_m = 0.0024 + 0.0085 * rng.random() ** 2.5
        reach = grain_m * pixels_per_metre
        area, u, v = local_patch(
            rng.uniform(0.0, SIZE, size=2), rng.uniform(0.0, np.pi),
            reach, reach * rng.uniform(0.53, 0.88),
        )
        outline = np.abs(u) ** 2.2 + (v + 0.17 * u) ** 2
        pore = np.maximum(0.0, 1.0 - outline) ** 1.45
        lip = np.maximum(0.0, 1.0 - 5.0 * np.abs(outline - 0.80))
        depth = rng.uniform(0.00012, 0.00049)
        height[area] += depth * (0.15 * lip - pore)
        pigment[area] += rng.uniform(0.5, 2.9) * lip - rng.uniform(3.0, 10.0) * pore
        roughness[area] += 0.040 * pore - 0.009 * lip

    base = np.array([186.5, 185.0, 181.5], dtype=np.float32)
    tone = (0.60 * mineral + 0.40 * chalk)[:, :, None]
    colour = base + pigment[:, :, None] + tone * np.array([4., 0., -4.], dtype=np.float32)
    roughness = np.clip(roughness, 0.74, 0.87)
    # Put the repeat boundary through typical grain on both axes.
    return tuple(np.roll(layer, -134, axis=0) for layer in (height, colour, roughness))


def bake():
    return material_levels(*dressed_limestone(), PERIOD)


def build(output, preview):
    output.mkdir(parents=True, exist_ok=True)
    for channel, levels in bake().items():
        path = output / f"tower-dressed-stone-{channel}.ktx2"
        write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab dressed tower limestone")
        print(f"{path.name}  {path.stat().st_size:,} bytes  {len(levels)} levels")
        if preview:
            from PIL import Image

            preview.mkdir(parents=True, exist_ok=True)
            Image.fromarray(levels[0]).save(preview / f"tower-dressed-stone-{channel}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
