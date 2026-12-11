"""Bake an original, honed terrazzo field for apartment lobbies.

Requires NumPy and zstandard. Pillow is needed only for optional previews.
Run: python tools/art_pipeline/build_apartment_lobby_terrazzo.py assets/kits/surfaces
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, noise, write_ktx2
from build_library138_surfaces import mips


PERIOD = 1.60
LUMA = np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
MINERALS = np.array([
    [224., 219., 208.],  # Pale marble
    [210., 205., 191.],  # Chalk gray
    [189., 180., 163.],  # Warm limestone
    [163., 158., 148.],  # Weathered gray
    [146., 136., 126.],  # Sandstone
    [114., 116., 110.],  # Sparse charcoal chips
], dtype=np.float32)
WEIGHTS = [0.20, 0.19, 0.19, 0.20, 0.15, 0.07]


def terrazzo():
    rng = np.random.default_rng(2026120542)
    pixels_per_metre = SIZE / PERIOD

    def field(waves):
        phase = rng.integers(0, SIZE, size=2)
        return np.roll(noise(rng, waves), phase, axis=(0, 1)) - 0.5

    blend = 0.64 * field(6) + 0.36 * field(16)
    fines = field(154)
    pigment = 8.0 * blend + 3.5 * fines
    colour = np.array([194., 190., 181.], dtype=np.float32) + pigment[:, :, None]
    height = 0.00015 * blend + 0.00013 * fines
    roughness = 0.605 + 0.048 * blend + 0.044 * fines
    weights = np.cumsum(WEIGHTS)

    # Put fine aggregate in the field first; the larger cut chips read above it.
    for count, smallest, variation, curvature in ((3500, 0.005, 0.010, 1.5), (2700, 0.014, 0.020, 1.0)):
        for _ in range(count):
            diameter = smallest + variation * rng.random() ** curvature
            length = 0.5 * diameter * pixels_per_metre
            area, u, v = local_patch(
                rng.uniform(0., SIZE, size=2), rng.uniform(0., np.pi),
                length, length * rng.uniform(0.56, 0.96),
            )
            skew = rng.uniform(-0.34, 0.34)
            across = v + u * skew
            sides = (
                np.abs(u + 0.30 * across) * rng.uniform(0.94, 1.13),
                np.abs(across - 0.09 * u) * rng.uniform(0.89, 1.23),
                np.abs(0.72 * u - 0.73 * across + rng.uniform(-0.16, 0.16)),
            )
            boundary = np.maximum.reduce(sides)
            covered = np.clip((1.0 - boundary) * min(3.5, length * 1.5), 0., 1.)
            mineral = np.searchsorted(weights, rng.random())
            grain = np.clip(2.6 * (u - 0.61 * across), -3., 3.)
            speck = MINERALS[mineral] + (rng.uniform(-6., 6.) + grain)[:, :, None]
            colour[area] += (speck - colour[area]) * covered[:, :, None]

            # Ground chips and paste share a plane. Tiny material offsets drive the normal map.
            height[area] += rng.uniform(-0.00012, 0.00012) * covered
            finish = rng.uniform(0.507, 0.625)
            roughness[area] += (finish - roughness[area]) * covered

    # The runtime applies the finish tint around this common albedo reference.
    colour += 185.0 - (colour @ LUMA).mean()
    return height, colour, roughness


def bake():
    return mips(*terrazzo(), PERIOD)


def build(output, preview):
    output.mkdir(parents=True, exist_ok=True)
    for channel, levels in bake().items():
        path = output / f"apartment-lobby-terrazzo-{channel}.ktx2"
        write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab apartment lobby terrazzo")
        print(f"{path.name}  {path.stat().st_size:,} bytes  {len(levels)} levels")
        if preview:
            from PIL import Image

            preview.mkdir(parents=True, exist_ok=True)
            Image.fromarray(levels[0]).save(preview / f"apartment-lobby-terrazzo-{channel}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
