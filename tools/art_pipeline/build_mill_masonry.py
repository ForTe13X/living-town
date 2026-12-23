"""Draw a seamless, original running-bond mill wall albedo. Requires Pillow."""

from argparse import ArgumentParser
from math import pi, sin
from pathlib import Path
from random import Random

from PIL import Image


SIZE = 384
ROWS = 12
BRICKS = 4
HEIGHT = SIZE // ROWS
WIDTH = SIZE // BRICKS


def build(output):
    rng = Random(519413)
    shades = [[rng.uniform(-14, 14) for _ in range(BRICKS)] for _ in range(ROWS)]
    pixels = []
    for y in range(SIZE):
        row = y // HEIGHT
        for x in range(SIZE):
            # Joints meander a fraction of a pixel. Each period divides the tile,
            # so the courses continue across material and world-cell boundaries.
            bed = (y + 0.63 * sin(2*pi*x/96) + 0.40 * sin(2*pi*x/48)) % HEIGHT
            offset = (x + (row % 2) * WIDTH // 2) % SIZE
            head = (offset + 0.7 * sin(2*pi*y/32)) % WIDTH
            gap = min(bed, HEIGHT - bed, head, WIDTH - head)
            strength = max(0.0, min(1.0, (gap - 1.15) / 2.15))
            fired = shades[row][offset // WIDTH]
            soft = 3.5*sin(2*pi*(x+2*y)/96) + 3.3*sin(2*pi*(3*x-y)/128)
            grit = rng.gauss(0, 5.0)
            brick = (
                118 + fired + soft + grit,
                70 + 0.80*fired + soft + grit,
                51 + 0.62*fired + soft + grit,
            )
            mortar = (170 + grit, 148 + grit, 119 + grit)
            pixels.append(tuple(round(a + (b-a)*strength) for a, b in zip(mortar, brick)))

    image = Image.new("RGB", (SIZE, SIZE))
    image.putdata(pixels)
    if output.suffix.lower() == ".ktx2":
        from compile_assets import write_surface_ktx2_triplet
        stem = output.name.removesuffix("-Diffuse.ktx2").removesuffix(".ktx2")
        write_surface_ktx2_triplet(output.parent, stem, image, 0.85, target_size=1024)
    else:
        output.parent.mkdir(parents=True, exist_ok=True)
        image.save(output, optimize=True)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path,
                        default=Path(__file__).resolve().parents[2]
                        / "assets/kits/surfaces/mill-running-bond-Diffuse.ktx2")
    build(parser.parse_args().output)
