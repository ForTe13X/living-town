"""Bake a washable kitchen floor and a modular freestanding work counter."""

from argparse import ArgumentParser
from math import sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_kitchen_wall_run import slab
from build_tract_shops import bar_pull, finish_maps, metal, wood


SIZE = 384
TILE = SIZE // 4


def quarry(output):
    diffuse = Image.new("RGB", (SIZE, SIZE))
    colors = diffuse.load()
    height = []
    rng = Random(12927)
    tiles = [rng.randrange(-9, 10) for _ in range(16)]
    for y in range(SIZE):
        row = []
        for x in range(SIZE):
            u, v = x % TILE + 0.5, y % TILE + 0.5
            edge = min(u, v, TILE - u, TILE - v)
            bevel = max(0.0, min(1.0, (edge - 0.55) / 1.85))
            grain = rng.randrange(-5, 6) + 2.3 * sin(x * 0.24 + 1.8 * sin(y * 0.15))
            shade = 27 * (bevel - 1) + tiles[4 * (y // TILE) + x // TILE] + grain
            colors[x, y] = tuple(round(c + shade) for c in (186, 179, 164))
            row.append(0.31 * bevel + grain * 0.003)
        height.append(row)
    normal = Image.new("RGB", (SIZE, SIZE))
    vectors = normal.load()
    for y in range(SIZE):
        for x in range(SIZE):
            nx = height[y][(x - 1) % SIZE] - height[y][(x + 1) % SIZE]
            ny = height[(y + 1) % SIZE][x] - height[(y - 1) % SIZE][x]
            scale = 127.5 / sqrt(nx * nx + ny * ny + 1)
            vectors[x, y] = tuple(round(127.5 + v * scale) for v in (nx, ny, 1.0))
    output.mkdir(parents=True, exist_ok=True)
    diffuse.save(output / "kitchen129-quarry-Diffuse.png", optimize=True)
    normal.save(output / "kitchen129-quarry-nor_gl.png", optimize=True)


def counter(textures, output):
    model = Model("kitchen129-peninsula", textures)
    frame = wood(model, "Oiled oak framework", (0.69, 0.55, 0.38))
    top = wood(model, "Laminated end grain and alternating oak boards", (0.94, 0.78, 0.55))
    blue = model.material("Deep pine enamel", (0.16, 0.30, 0.28), 0.68, base="enamel.jpg", arm="enamel-arm.jpg")
    rubber = model.material("Black adjustable pads", (0.13, 0.15, 0.14), 0.86)
    brass = metal(model, "Satin aged brass", (0.64, 0.48, 0.30))

    for x in (-0.426, 0.426):
        for z in (-0.285, 0.285):
            model.box(frame, (x, 0.451, z), (0.075, 0.850, 0.074))
            model.box(rubber, (x, 0.015, z), (0.073, 0.030, 0.072))
    for z in (-0.284, 0.284):
        model.box(frame, (0., 0.204, z), (0.886, 0.090, 0.072))
        model.box(frame, (0., 0.771, z), (0.899, 0.172, 0.079))
    for x in (-0.428, 0.428):
        model.box(frame, (x, 0.193, 0.), (0.074, 0.065, 0.582))
        model.box(frame, (x, 0.747, 0.), (0.073, 0.173, 0.561))
    for i in range(7):
        model.box(frame, (-0.368 + 0.123 * i, 0.232, 0.), (0.11, 0.028, 0.533))
    slab(model, frame, -0.480, 0.480, -0.362, 0.362, 0.847, 0.890)
    slab(model, blue, -0.395, 0.395, -0.342, -0.315, 0.716, 0.819)
    slab(model, blue, -0.395, 0.395, 0.315, 0.342, 0.716, 0.819)
    for x in (-0.213, 0.213):
        bar_pull(model, brass, x, 0.767, -0.346, 0.134)
    slab(model, top, -0.499, 0.499, -0.379, 0.379, 0.888, 0.920)
    model.write(output)

    # The rear extension belongs only at the fitted elbow. Its far edge touches the wall run.
    bridge = Model("kitchen129-peninsula-join", textures)
    bridge_top = wood(bridge, "Oak counter splice", (0.94, 0.78, 0.55))
    slab(bridge, bridge_top, -0.321, 0.321, 0.379, 0.501, 0.889, 0.920)
    bridge.write(output)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits")
    output = parser.parse_args().output
    (output / "models").mkdir(parents=True, exist_ok=True)
    quarry(output / "surfaces")
    with TemporaryDirectory() as directory:
        textures = Path(directory)
        finish_maps(textures)
        counter(textures, output / "models")


if __name__ == "__main__":
    main()
