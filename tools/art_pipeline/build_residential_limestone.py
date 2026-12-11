"""Bake original, fine-grained limestone paving with a 1.70 m repeat.

Requires NumPy and zstandard. Pillow is needed only for optional previews.
Run: python tools/art_pipeline/build_residential_limestone.py assets/kits/surfaces
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, material_levels, noise, write_ktx2


PERIOD = 1.70


def limestone():
    rng = np.random.default_rng(2026120509)

    def field(waves):
        phase = rng.integers(0, SIZE, 2)
        return np.roll(noise(rng, waves), phase, axis=(0, 1)) - 0.5

    cloud = 0.50 * field(5) + 0.32 * field(9) + 0.18 * field(17)
    chalk, fines, grain = field(42), field(155), field(219)

    pigment = 23.0 * cloud + 8.0 * chalk + 11.0 * fines + 4.0 * grain
    height = 0.0024 * cloud + 0.0011 * chalk + 0.0011 * fines + 0.00063 * grain
    roughness = 0.81 + 0.078 * chalk + 0.063 * fines + 0.027 * grain
    pixels_per_metre = SIZE / PERIOD

    # Short, feathered facets indicate a split face without scored seams.
    for i in range(370):
        length = pixels_per_metre * rng.uniform(0.011, 0.058)
        angle = 0.35 + rng.uniform(-0.52, 0.52) + (i % 3) * np.pi / 3
        area, u, v = local_patch(
            rng.uniform(0, SIZE, 2), angle, length, length * rng.uniform(0.28, 0.65)
        )
        wedge = v + 0.22 * u * u
        facet = np.maximum(0.0, 1.0 - u * u - wedge * wedge) ** 1.8
        ramp = np.clip(0.65 + 0.50 * wedge, 0.0, 1.0)
        pigment[area] += rng.uniform(-3.8, 4.4) * ramp * facet
        height[area] += rng.uniform(-0.0011, 0.0013) * ramp * facet

    # Vary the size and completeness of small pale fossil fragments.
    for _ in range(900):
        diameter = 0.008 + 0.028 * rng.random() ** 2.2
        length = 0.5 * diameter * pixels_per_metre
        area, u, v = local_patch(
            rng.uniform(0, SIZE, 2), rng.uniform(0, np.pi), length, length * rng.uniform(0.49, 0.88)
        )
        radius = np.hypot(u + 0.22 * v * v, v)
        rim = np.clip(1.0 - 3.7 * np.abs(radius - 0.66), 0.0, 1.0)
        fragment = rim * np.clip(0.67 + rng.uniform(0.35, 1.15) * u, 0.0, 1.0)
        core = np.maximum(0.0, 1.0 - 1.7 * radius) ** 2
        pigment[area] += rng.uniform(2.8, 12.0) * fragment - rng.uniform(3.0, 9.0) * core
        height[area] += 0.00040 * fragment - 0.00042 * core
        roughness[area] += 0.023 * core - 0.010 * fragment

    base = np.array([187.0, 185.0, 180.0], dtype=np.float32)
    honey = (0.55 * cloud + 0.45 * chalk)[:, :, None] * np.array([3.0, 0.0, -3.0], dtype=np.float32)
    colour = base + pigment[:, :, None] + honey
    roughness = np.clip(roughness, 0.74, 0.88)
    # Put the repeat boundary through ordinary grain, away from unusually smooth rows.
    return tuple(np.roll(layer, (-111, -140), axis=(0, 1)) for layer in (height, colour, roughness))


def bake():
    return material_levels(*limestone(), PERIOD)


def build(output, preview):
    output.mkdir(parents=True, exist_ok=True)
    for channel, mips in bake().items():
        path = output / f"residential-limestone-{channel}.ktx2"
        write_ktx2(path, mips, channel == "Diffuse", writer=b"Survival Lab residential limestone")
        print(f"{path.name}  {path.stat().st_size:,} bytes  {len(mips)} levels")
        if preview:
            from PIL import Image

            preview.mkdir(parents=True, exist_ok=True)
            Image.fromarray(mips[0]).save(preview / f"residential-limestone-{channel}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
