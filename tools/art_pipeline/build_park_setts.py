"""Bake a seamless fine-grained stone finish for the fitted park setts."""

from argparse import ArgumentParser
from math import cos, sin, tau
from pathlib import Path
from random import Random

from PIL import Image


ROOT = Path(__file__).resolve().parents[2]


def stone(size):
    rng = Random(126038)
    fields = [(7, 11, 6.5), (11, -13, 4.0), (27, 19, 2.9), (43, -37, 1.8)]
    texture = Image.new("RGB", (size, size))
    pixels = texture.load()
    for y in range(size):
        v = tau * (y + 0.5) / size
        for x in range(size):
            u = tau * (x + 0.5) / size
            grain = sum(weight * sin(a * u + b * v) for a, b, weight in fields)
            seam = cos(3 * u - 2 * v + 0.7 * sin(4 * v))
            flake = rng.uniform(-10, 10)
            if seam > 0.94:
                grain += 4.0 * (seam - 0.94) / 0.06
            value = round(213 + grain + flake)
            pixels[x, y] = (value, value - 3, value - 9)
    return texture


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/surfaces/park-setts-Diffuse.ktx2")
    path = parser.parse_args().output
    img = stone(512)
    if path.suffix.lower() == ".ktx2":
        from compile_assets import write_surface_ktx2_triplet
        stem = path.name.removesuffix("-Diffuse.ktx2").removesuffix(".ktx2")
        write_surface_ktx2_triplet(path.parent, stem, img, 0.82, target_size=1024)
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        img.save(path, optimize=True)


if __name__ == "__main__":
    main()
