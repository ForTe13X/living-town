"""Bake original buff and earth-tone fired-clay paving in a running bond.

Requires NumPy and zstandard. Pillow is needed only for optional previews.
Run: python tools/art_pipeline/build_corner_clay_setts.py assets/kits/surfaces
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, material_levels, noise, write_ktx2
from build_library138_surfaces import rounded_edge


PERIOD = 1.60
COURSE, LENGTH, JOINT = 0.10, 0.20, 0.0065
CLAYS = np.array([
    [217., 184., 147.],  # Buff fired clay
    [199., 164., 128.],  # Warm sand
    [192., 145., 113.],  # Clay earth
    [174., 135., 110.],  # Dark kiln edge
    [157., 123., 102.],  # Umber
], dtype=np.float32)


def clay_setts():
    rng = np.random.default_rng(2026120603)
    rows, columns = round(PERIOD / COURSE), round(PERIOD / LENGTH)
    axis = (np.arange(SIZE, dtype=np.float32) + 0.5) * (PERIOD / SIZE)
    y = axis[:, None]
    row = np.floor(y / COURSE).astype(int)
    x = np.remainder(axis[None, :] + (row % 2) * LENGTH * 0.5, PERIOD)
    col = np.floor(x / LENGTH).astype(int)
    u = np.remainder(x, LENGTH) - LENGTH * 0.5
    v = np.remainder(y, COURSE) - COURSE * 0.5

    def per_sett(lo, hi):
        return rng.uniform(lo, hi, size=(rows, columns))[row, col]

    def field(waves):
        offset = rng.integers(0, SIZE, size=2)
        return np.roll(noise(rng, waves), offset, axis=(0, 1)) - 0.5

    radius = per_sett(0.0024, 0.0055)
    qx = np.abs(u) - (0.5 * (LENGTH - JOINT) - radius)
    qy = np.abs(v) - (0.5 * (COURSE - JOINT) - radius)
    distance = radius - np.hypot(np.maximum(qx, 0.), np.maximum(qy, 0.)) - np.minimum(np.maximum(qx, qy), 0.)

    # One local weathered edge is occasionally deeper than its normal fillet.
    chip_x = np.abs(u - per_sett(-0.072, 0.072)) / per_sett(0.008, 0.021)
    side = np.where(per_sett(0., 1.) < 0.5, -1., 1.)
    chip_y = np.abs(v - side * COURSE * 0.46) / per_sett(0.007, 0.018)
    chip_shape = np.maximum(0., 1. - np.hypot(chip_x, chip_y))
    damaged = per_sett(0., 1.) < 0.32
    distance -= chip_shape * per_sett(0.004, 0.012) * damaged
    laid = rounded_edge(distance + 0.0018, 0.0040)
    bevel = rounded_edge(distance + 0.002, 0.0085)

    cloud = 0.62 * field(6) + 0.38 * field(13)
    clay_grain, grit = field(91), field(184)
    random_clay = rng.choice(len(CLAYS), size=(rows, columns), p=[0.44, 0.25, 0.16, 0.10, 0.05])
    kiln = CLAYS[random_clay[row, col]]
    kiln += per_sett(-6., 6.)[..., None]
    kiln += (12. * cloud + 7.2 * clay_grain + 4.5 * grit)[..., None]
    kiln -= (1. - bevel[..., None]) * np.array([10., 8., 5.], dtype=np.float32)
    bed = np.array([159., 146., 129.], dtype=np.float32) + (9. * cloud + 12. * grit)[..., None]
    colour = kiln * laid[..., None] + bed * (1. - laid[..., None])

    level = per_sett(0.0035, 0.0049)
    height = bevel * (level + 0.00032 * clay_grain) + 0.00049 * grit
    roughness = 0.795 + 0.045 * clay_grain + 0.036 * grit + 0.066 * (1. - laid)
    pixels_per_metre = SIZE / PERIOD
    for _ in range(800):
        length = pixels_per_metre * rng.uniform(0.0021, 0.0057)
        area, x, y = local_patch(rng.uniform(0, SIZE, size=2), rng.uniform(0, np.pi),
                                 length, length * rng.uniform(0.50, 0.92))
        pores = np.maximum(0., 1. - x * x - y * y) ** 2 * laid[area]
        colour[area] -= rng.uniform(1.6, 7.9) * pores[..., None]
        height[area] -= rng.uniform(0.00008, 0.00031) * pores
        roughness[area] += 0.013 * pores
    return height, colour, np.clip(roughness, 0.744, 0.894)


def bake():
    return material_levels(*clay_setts(), PERIOD)


def build(output, preview):
    output.mkdir(parents=True, exist_ok=True)
    for channel, levels in bake().items():
        path = output / f"corner-clay-setts-{channel}.ktx2"
        write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab corner clay setts")
        print(f"{path.name}  {path.stat().st_size:,} bytes  {len(levels)} levels")
        if preview:
            from PIL import Image

            preview.mkdir(parents=True, exist_ok=True)
            Image.fromarray(levels[0]).save(preview / f"corner-clay-setts-{channel}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
