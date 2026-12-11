"""Build original parking island hardware for the civic and hospital kit.

Both modules use a floor-centred pivot, +Y up, and -Z as the display side.
The lower board identifies the public pedestrian route.
Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_hospital83_parking.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_focal_furniture import perimeter
from build_parlor_seating import circle_part


def finishes(folder):
    rng = Random(198383)
    fields = [
        ("parking", (270, 240), (39, 76, 109)),
        ("walk", (270, 120), (217, 208, 174)),
        ("zinc", (208, 256), (142, 152, 145)),
        ("bollard", (236, 208), (184, 149, 76)),
    ]
    for name, (width, height), color in fields:
        image = Image.new("RGB", (width, height))
        pixels = image.load()
        for y in range(height):
            for x in range(width):
                wear = rng.randrange(-4, 5)
                base = sin(x / 14 + 1.2 * sin(y / 30)) * 3
                base += sin(y / 33 + cos(x / 9)) * 4
                pixels[x, y] = tuple(round(p + wear + base) for p in color)
        draw = ImageDraw.Draw(image)
        cream = (235, 224, 192)
        blue = (40, 76, 108)
        if name == "parking":
            draw.rounded_rectangle((8, 8, 261, 231), radius=16, outline=cream, width=4)
            draw.text((135, 97), "P", font=ImageFont.load_default(size=160), fill=cream,
                      stroke_width=2, anchor="mm")
            draw.line((33, 176, 237, 176), fill=(188, 184, 155), width=2)
            draw.text((135, 202), "PARKING", font=ImageFont.load_default(size=30), fill=cream,
                      anchor="mm")
        if name == "walk":
            draw.rounded_rectangle((8, 8, 261, 111), radius=12, outline=blue, width=4)
            draw.line((137, 19, 137, 101), fill=(125, 139, 137), width=2)
            draw.ellipse((78, 19, 94, 35), fill=blue)
            draw.line([(85, 43), (79, 67), (69, 84), (54, 94)], fill=blue, width=10)
            draw.line([(79, 66), (97, 79), (107, 96)], fill=blue, width=10)
            draw.line([(83, 47), (99, 57), (112, 56)], fill=blue, width=8)
            draw.line([(82, 45), (69, 51), (61, 64)], fill=blue, width=8)
            draw.text((196, 43), "WALK", font=ImageFont.load_default(size=35),
                      fill=blue, anchor="mm")
            draw.text((196, 76), "ROUTE", font=ImageFont.load_default(size=29),
                      fill=blue, anchor="mm")
        for _ in range(170):
            x, y = rng.randrange(width), rng.randrange(height)
            if name in ("parking", "walk") and 14 < x < width - 14 and 14 < y < height - 14:
                continue
            span = rng.randrange(1, 7)
            end = min(width - 1, x + span)
            shade = rng.choice((10, 15, 24, -11))
            tone = tuple(max(0, min(255, c + shade)) for c in pixels[x, y])
            draw.line((x, y, end, y), fill=tone)
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)


def plate(model, front, rear, rim, centre, width, height):
    frame = perimeter(width, height, .027)
    cx, cy = centre
    loops = [
        [(cx + u * spread, cy + v * spread, z) for u, v in frame]
        for spread, z in ((.97, -.022), (1., -.036), (.978, -.049))
    ]
    for a, b in pairwise(loops):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            model.quad(rim, [a[i], b[i], b[j], a[j]])
    n = len(frame)
    for i in range(0, n, 2):
        far, near = loops[0], loops[-1]
        j = (i + 2) % n
        model.quad(rear, [(cx, cy, far[0][2]), far[i], far[i + 1], far[j]])
        corners = [(cx, cy, near[0][2]), near[j], near[i + 1], near[i]]
        model.faces[front].append(
            [(p, (0, 0, -1), (-1, 0, 0, -1),
              (.5 - (p[0] - cx) / (width * .978), .5 - (p[1] - cy) / (height * .978)))
             for p in corners]
        )


def parking_post(folder):
    m = Model("hospital83-parking-post", folder)
    blue = m.material("Weathered blue enamel parking face", (1, 1, 1), .72, base="parking.jpg")
    cream = m.material("Cream enamel pedestrian face", (1, 1, 1), .68, base="walk.jpg")
    zinc = m.material("Mottled hot-dip galvanised plate and post", (1, 1, 1), .57, .42, base="zinc.jpg")
    rim = m.material("Rolled aluminium sign edges", (.39, .42, .395), .53, .53)
    cast = m.material("Cast steel ground shoe", (.236, .268, .244), .72, .34)
    dark = m.material("Drain openings and sleeve gasket", (.075, .083, .074), .81)
    bolt = m.material("Pale galvanised screw heads", (.52, .49, .40), .49, .55)

    circle_part(m, cast, (0, 0, 0), [
        (0, .105, .105), (.021, .105, .105), (.033, .090, .090),
    ], 16)
    circle_part(m, zinc, (0, .028, .011), [
        (0, .060, .060), (.041, .060, .060), (.070, .044, .045), (.112, .043, .044),
    ], 16)
    for x in (-.059, .059):
        for z in (-.052, .052):
            circle_part(m, bolt, (x, .031, z), [(0, .010, .010), (.009, .009, .009)], 8)
    m.box(zinc, (0, 1.188, .023), (.045, 2.124, .049))
    for x in (-.023, .023):
        m.box(zinc, (x, 1.156, .045), (.015, 2.135, .027))
    m.box(dark, (0, 2.258, .031), (.063, .017, .060))

    for y in (.260, .385, .510, .635, .760, .885, 1.010, 1.135, 1.260, 1.385, 1.800):
        m.box(dark, (0, y, -.003), (.012, .015, .005))
    for y in (1.560, 1.692, 1.937, 2.255):
        m.box(rim, (0, y, .006), (.164, .046, .051))
        m.box(bolt, (0, y, .049), (.025, .023, .021))
    plate(m, blue, zinc, rim, (0, 2.102), .570, .496)
    plate(m, cream, zinc, rim, (.008, 1.626), .526, .244)
    for y in (1.522, 1.724, 1.875, 2.332):
        m.box(bolt, (0, y, -.051), (.014, .013, .006))
    return m


def bollard(folder):
    m = Model("hospital83-island-bollard", folder)
    cast = m.material("Cast protective shoe and cap", (.29, .28, .238), .72, .24)
    enamel = m.material("Faded ochre road bollard enamel", (1, 1, 1), .74, base="bollard.jpg")
    black = m.material("Old black visibility band", (.118, .139, .13), .83)
    cream = m.material("Pale reflective ribbon", (.76, .68, .47), .52)

    circle_part(m, cast, (0, 0, 0), [
        (0, .104, .104), (.022, .104, .104), (.041, .083, .083),
    ], 14)
    m.box(cast, (0, .035, -.077), (.073, .039, .043))
    for x in (-.019, .019):
        m.box(cream, (x, .056, -.080), (.011, .007, .015))
    sides = 14

    def ring(y, rx, rz, incline=0):
        return [(rx * cos(tau * i / sides), y + incline * sin(tau * i / sides),
                 rz * sin(tau * i / sides)) for i in range(sides)]

    steps = [
        (.037, .079, .079, 0, cast), (.081, .083, .082, 0, cast),
        (.454, .076, .074, 0, enamel), (.493, .076, .074, 0, cream),
        (.522, .075, .073, 0, black), (.548, .074, .072, 0, cream),
        (.611, .073, .071, 0, enamel), (.658, .073, .071, .027, cast),
        (.663, .064, .062, .024, cast),
    ]
    loops = [(ring(y, rx, rz, tilt), target) for y, rx, rz, tilt, target in steps]
    for (lower, _), (upper, target) in pairwise(loops):
        for i in range(sides):
            j = (i + 1) % sides
            tex = (i / sides, 0, (i + 1) / sides, 1)
            m.quad(target, [lower[i], upper[i], upper[j], lower[j]], tex)
    cap = loops[-1][0]
    for i in range(0, sides, 2):
        m.quad(cast, [(0, .663, 0), cap[(i + 2) % sides], cap[i + 1], cap[i]])
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="hospital83-parking-") as temporary:
        folder = Path(temporary)
        finishes(folder)
        parking_post(folder).write(args.output)
        bollard(folder).write(args.output)


if __name__ == "__main__":
    main()
