"""Bake an original, seamless satin timber finish for tinted door joinery.

Requires NumPy and zstandard. Pillow is needed for optional previews.
Run: python tools/art_pipeline/build_door_timber.py assets/kits/surfaces
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, halve, local_patch, material_levels, noise, write_ktx2


PERIOD = 1.0


def streaks(rng, x, y, across, along):
    """Sample a periodic grain field, elongated along the texture's V axis."""
    grid = rng.random((along, across), dtype=np.float32) - 0.5
    x = (x + rng.random()) * across
    y = (y + rng.random()) * along
    col = np.floor(x).astype(np.int32)
    row = np.floor(y).astype(np.int32)
    s = x - col
    t = y - row
    s = s * s * (3.0 - 2.0 * s)
    t = t * t * (3.0 - 2.0 * t)
    left, right = col % across, (col + 1) % across
    top, bottom = row % along, (row + 1) % along
    a = grid[top, left] * (1.0 - s) + grid[top, right] * s
    b = grid[bottom, left] * (1.0 - s) + grid[bottom, right] * s
    return (a * (1.0 - t) + b * t).astype(np.float32)


def bake():
    rng = np.random.default_rng(2026120504)
    coordinate = (np.arange(SIZE, dtype=np.float32) + 0.5) / SIZE
    y = coordinate[:, None]
    x = coordinate[None, :] + 0.031 * (noise(rng, 5) - 0.5)
    x += 0.008 * (noise(rng, 11) - 0.5)

    figure = streaks(rng, x, y, 16, 3)
    bands = streaks(rng, x, y, 45, 5)
    fibre = streaks(rng, x, y, 154, 16)
    coating = noise(rng, 125) - 0.5

    # Diffuse contrast stays low enough for the selected paint or stain tint.
    pigment = 7.0 * figure + 15.0 * bands + 8.0 * fibre + 1.6 * coating
    height = 0.00062 * bands + 0.00033 * fibre + 0.00011 * coating
    roughness = 0.47 - 0.045 * bands + 0.021 * coating

    for _ in range(860):
        area, u, v = local_patch(
            rng.uniform(0.0, SIZE, size=2),
            np.pi / 2 + rng.uniform(-0.065, 0.065),
            rng.uniform(2.5, 15.0),
            rng.uniform(0.55, 1.45),
        )
        pore = np.maximum(0.0, 1.0 - u * u - (v + 0.18 * u * u) ** 2) ** 2
        pigment[area] -= rng.uniform(2.0, 6.5) * pore
        height[area] -= rng.uniform(0.00012, 0.00032) * pore
        roughness[area] += 0.028 * pore

    tint = np.array([186.0, 185.0, 183.0], dtype=np.float32)
    colour = pigment[:, :, None] + tint
    levels = material_levels(height, colour, roughness, PERIOD)

    # Reuse the shared diffuse, normal and AO baker. Its mineral roughness
    # range is too matte for coated wood, so pack a separate satin G channel.
    for level in levels["arm"]:
        level[..., 1] = np.rint(roughness * 255.0).astype(np.uint8)
        if roughness.shape[0] > 1:
            roughness = halve(roughness)
    return levels


def build(output, preview):
    output.mkdir(parents=True, exist_ok=True)
    for channel, mips in bake().items():
        path = output / f"door-timber-{channel}.ktx2"
        write_ktx2(path, mips, channel == "Diffuse", writer=b"Survival Lab satin door timber")
        print(f"{path.name}  {path.stat().st_size:,} bytes  {len(mips)} levels")
        if preview:
            from PIL import Image

            preview.mkdir(parents=True, exist_ok=True)
            Image.fromarray(mips[0]).save(preview / f"door-timber-{channel}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
