"""Original maple-framed river diptych, woven hospital rug and washable wall finish."""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from PIL import Image, ImageOps


def rug(folder):
    rng = Random(611543)
    im = Image.new("RGB", (384, 512))
    pixels = im.load()
    for y in range(im.height):
        for x in range(im.width):
            # Broad bound border, contrasting double pinstripe and herringbone wool field.
            edge = min(x, im.width - 1 - x, y, im.height - 1 - y)
            base = (43, 66, 56)
            if edge < 5:
                base = (48, 58, 48)
            elif edge < 12 or 17 < edge < 21:
                base = (111, 119, 89)
            elif edge < 26:
                base = (63, 84, 66)
            rib = (x + (y if x // 9 % 2 else -y)) % 5
            thread = 5 * sin(1.5 * x) + (4 if rib < 2 else -2)
            delta = round(thread + rng.uniform(-7, 7))
            pixels[x, y] = tuple(v + delta for v in base)
    im.save(folder / "waiting-wool.jpg", quality=95)
    m = Model("nursing-waiting-rug", folder)
    braid = m.material("Dark overlocked edge", (0.13, 0.17, 0.12), 0.96)
    wool = m.material(
        "Spruce wool herringbone", (1, 1, 1), 0.98, base="waiting-wool.jpg"
    )
    m.box(braid, (0, 0.008, 0), (1, 0.012, 1))
    m.quad(
        wool,
        [
            (-0.5, 0.0145, 0.5),
            (0.5, 0.0145, 0.5),
            (0.5, 0.0145, -0.5),
            (-0.5, 0.0145, -0.5),
        ],
    )
    return m


def picture(folder, source):
    pair = ImageOps.fit(
        Image.open(source).convert("RGB"), (880, 300), centering=(0.5, 0.50)
    )
    pair.save(folder / "waiting-diptych.jpg", quality=95)
    m = Model("nursing-river-diptych", folder)
    frame = m.material("Oiled maple moulding", (0.45, 0.278, 0.148), 0.42)
    brass = m.material("Warm brass inner slip", (0.58, 0.44, 0.25), 0.37, 0.47)
    paper = m.material("Warm conservation mat", (0.89, 0.85, 0.73), 0.92)
    paint = m.material(
        "Fine art river panorama", (0.99, 0.98, 0.95), 0.87, base="waiting-diptych.jpg"
    )
    for i, x in enumerate((0.457, -0.457)):
        m.box(frame, (x, 1.640, 0.447), (0.889, 0.659, 0.065))
        m.box(brass, (x, 1.640, 0.414), (0.844, 0.615, 0.010))
        m.box(paper, (x, 1.640, 0.408), (0.831, 0.602, 0.006))
        m.quad(
            paint,
            [
                (x + 0.391, 1.372, 0.403),
                (x - 0.391, 1.372, 0.403),
                (x - 0.391, 1.908, 0.403),
                (x + 0.391, 1.908, 0.403),
            ],
            (i * 0.504, 0, i * 0.504 + 0.496, 1),
        )
    return m


def wall(folder):
    m = Model("nursing-hall-partition", folder)
    paint = m.material("Warm grey mineral paint", (0.71, 0.73, 0.69), 0.90)
    dado = m.material("Washable lower sage", (0.49, 0.57, 0.52), 0.68)
    skirt = m.material("Charcoal coved skirting", (0.21, 0.26, 0.24), 0.65)
    cap = m.material("Rounded rub rail", (0.51, 0.45, 0.35), 0.53)
    m.box(paint, (0, 1.179, 0.546), (1, 2.358, 0.095))
    m.box(dado, (0, 0.426, 0.493), (1, 0.852, 0.018))
    m.box(skirt, (0, 0.072, 0.482), (1, 0.144, 0.025))
    m.box(cap, (0, 0.879, 0.489), (1, 0.053, 0.034))
    m.box(cap, (0, 2.365, 0.547), (1, 0.035, 0.116))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as d:
        folder = Path(d)
        for model in [
            rug(folder),
            wall(folder),
            picture(folder, ROOT / "assets/kits/models/riverside-print.png"),
        ]:
            model.write(out)


if __name__ == "__main__":
    main()
