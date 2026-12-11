"""Bake a repeatable basketweave oak floor and its bevel normal map."""

from argparse import ArgumentParser
from math import hypot, pi, sin, sqrt
from pathlib import Path
from random import Random

from PIL import Image


ROOT = Path(__file__).resolve().parents[2]
SIZE = 384


def bake():
    diffuse = Image.new("RGB", (SIZE, SIZE))
    pixels = diffuse.load()
    heights = []
    random = Random(12877)
    boards = [(random.uniform(-12, 12), random.uniform(0, 2 * pi)) for _ in range(16)]
    for y in range(SIZE):
        row = []
        for x in range(SIZE):
            block_x, across = divmod(x + 0.5, SIZE / 2)
            block_y, along = divmod(y + 0.5, SIZE / 2)
            if int(block_x + block_y) % 2:
                across, along = along, across
            board, lateral = divmod(across, SIZE / 8)
            tone, phase = boards[int(block_y * 8 + block_x * 4 + board)]
            u, v = lateral * 8 / SIZE, along * 2 / SIZE
            grain = sin(37 * u + 1.4 * sin(4 * v + phase) + phase)
            grain += 0.44 * sin(131 * u + 2.6 * sin(7 * v + phase))
            fibre = sin(219 * u + 5 * v + phase) * sin(191 * u - 3 * v)
            edge = min(lateral, SIZE / 8 - lateral, along, SIZE / 2 - along)
            bevel = min(edge / 2.3, 1.0)
            shade = tone + 6.0 * grain + 2.1 * fibre - 27 * (1 - bevel)
            pixels[x, y] = tuple(round(base + shade * gain) for base, gain in [(167, 1), (116, 0.90), (73, 0.78)])
            row.append(0.49 * bevel + 0.023 * grain + 0.007 * fibre)
        heights.append(row)
    normal = Image.new("RGB", (SIZE, SIZE))
    vectors = normal.load()
    for y in range(SIZE):
        for x in range(SIZE):
            dx = heights[y][(x - 1) % SIZE] - heights[y][(x + 1) % SIZE]
            dy = heights[(y + 1) % SIZE][x] - heights[(y - 1) % SIZE][x]
            length = sqrt(1 + hypot(dx, dy) ** 2)
            vectors[x, y] = tuple(round(127.5 + 127.5 * value / length) for value in (dx, dy, 1))
    return diffuse, normal


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/surfaces")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    for channel, image in zip(("Diffuse", "nor_gl"), bake(), strict=True):
        image.save(output / f"living128-parquet-{channel}.png", optimize=True)


if __name__ == "__main__":
    main()
