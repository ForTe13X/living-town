"""Generate an original painted concrete masonry finish for the work block."""

from argparse import ArgumentParser
from math import pi, sin
from pathlib import Path
from random import Random

from PIL import Image

SIZE = 384
TWO_PI = 2 * pi


def build(output):
    rng = Random(52671)
    width, height = 96, 48
    tones = [[rng.uniform(-7, 7) for _ in range(4)] for _ in range(8)]
    pixels = []
    for y in range(SIZE):
        row = y // height
        for x in range(SIZE):
            across = (x + row % 2 * width // 2) % SIZE
            bed = (y + 0.55 * sin(TWO_PI*x/96)) % height
            head = (across + 0.5 * sin(TWO_PI*y/48)) % width
            lip = min(bed, height-bed, head, width-head)
            grout = max(0.0, min(1.0, (3.6-lip)/2.8))
            grain = rng.gauss(0, 3.6)
            if rng.random() < 0.019:
                grain -= rng.uniform(9, 20)
            cloud = 2.9*sin(TWO_PI*(x+y)/192) + 1.8*sin(TWO_PI*(x-y)/64)
            value = tones[row][across // width] + cloud + grain - 28 * grout
            pixels.append(tuple(round(channel + value) for channel in (182,178,165)))
    image = Image.new("RGB", (SIZE, SIZE))
    image.putdata(pixels)
    if output.suffix.lower() == ".ktx2":
        from compile_assets import write_surface_ktx2_triplet
        stem = output.name.removesuffix("-Diffuse.ktx2").removesuffix(".ktx2")
        write_surface_ktx2_triplet(output.parent, stem, image, 0.80, target_size=1024)
    else:
        output.parent.mkdir(parents=True, exist_ok=True)
        image.save(output, optimize=True)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path,
                        default=Path(__file__).resolve().parents[2]
                        / "assets/kits/surfaces/works-painted-block-Diffuse.ktx2")
    build(parser.parse_args().output)
