"""Bake repeatable weathered concrete aggregate and tangent normals for farm courts."""

from argparse import ArgumentParser
from math import cos, sin, sqrt, tau
from pathlib import Path
from random import Random

from PIL import Image


ROOT = Path(__file__).resolve().parents[2]
SIZE = 384


SEED = 130940


def bake(output):
    rng = Random(SEED)
    diffuse, normal = (Image.new("RGB", (SIZE, SIZE)) for _ in range(2))
    colors, normals = diffuse.load(), normal.load()
    heights = []
    for y in range(SIZE):
        row = []
        v = tau * (y + 0.5) / SIZE
        for x in range(SIZE):
            u = tau * (x + 0.5) / SIZE
            aggregate = rng.uniform(-6, 6) + 3 * sin(27 * u - 34 * v)
            pores = max(cos(41 * u + 9 * v) * sin(29 * v + 11 * u) - 0.62, 0)
            stain = 5 * sin(3 * u + 2 * v + 0.4 * sin(6 * v)) + 4 * sin(7 * v - 5 * u)
            grain = 3 * sin(8 * u + 57 * v)
            shade = stain + aggregate + grain - 36 * pores
            colors[x, y] = tuple(round(c + shade) for c in (181, 177, 165))
            row.append(0.003 * aggregate + 0.011 * grain - 0.26 * pores)
        heights.append(row)
    for y in range(SIZE):
        for x in range(SIZE):
            dx = heights[y][(x - 1) % SIZE] - heights[y][(x + 1) % SIZE]
            dy = heights[(y + 1) % SIZE][x] - heights[(y - 1) % SIZE][x]
            scale = 127.5 / sqrt(dx * dx + dy * dy + 1)
            normals[x, y] = tuple(round(127.5 + axis * scale) for axis in (dx, dy, 1.0))
    output.mkdir(parents=True, exist_ok=True)
    diffuse.save(output / "farm130-yard-concrete-Diffuse.png", optimize=True)
    normal.save(output / "farm130-yard-concrete-nor_gl.png", optimize=True)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/surfaces")
    bake(parser.parse_args().output)
