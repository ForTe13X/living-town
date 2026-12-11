"""Build the original HighStreet upstairs study desk in metres.

The pivot is the occupied floor-cell centre. +Y is up and the seated
working side is -Z. The top is flat at Y=.748 with open support throughout
the rectangle X[-.401, .401], Z[-.199, .185]. Accessories are separate.

Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_highstreet80_window_study.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_focal_furniture import perimeter


TOP_Y = .748
CENTRE_Z = -.008


def texture_inputs(folder):
    rng = Random(197980)
    for name, width, height in [("desk-veneer", 768, 384), ("desk-grain", 512, 192)]:
        image = Image.new("RGB", (width, height))
        pixels = image.load()
        top = name == "desk-veneer"
        for y in range(height):
            for x in range(width):
                grain = y + 2.2 * sin(x / 74 + cos(y / 45)) + 1.3 * sin(x / 133 + y / 7)
                shade = 12 * sin(grain / 9 + x / 180) + 5 * sin(grain * .80)
                noise = rng.randrange(-3, 4)
                base = (135, 90, 56) if top else (107, 69, 43)
                if top and (x < 44 or x > width - 45):
                    # Breadboard ends show grain across the main face.
                    shade = 10 * cos(x / 7 + y / 35) + 3 * sin(x / 2)
                    base = (121, 77, 48)
                if top and 132 < x < width - 133 and 55 < y < height - 49:
                    # Leather-lined writing area is flush with its timber edges.
                    grain = cos(x / 73) * sin(y / 63)
                    shade = 6 * grain + 2 * sin(x / 29 + y / 17)
                    base = (74, 96, 81)
                pixels[x, y] = tuple(round(c + shade + noise) for c in base)
        draw = ImageDraw.Draw(image)
        if top:
            draw.rectangle((132, 55, width - 133, height - 49), outline=(61, 65, 46), width=2)
            draw.rectangle((143, 67, width - 144, height - 62), outline=(155, 129, 73), width=2)
            for x in (145, width - 156):
                for y in (68, height - 73):
                    draw.ellipse((x, y, x + 11, y + 6), outline=(159, 137, 81))
            for x in (44, width - 45):
                draw.line((x, 0, x, height), fill=(84, 58, 38), width=1)
        for _ in range(400):
            x, y = rng.randrange(width), rng.randrange(height)
            shift = rng.randrange(-11, 16)
            color = tuple(c + shift for c in pixels[x, y])
            tip = min(x + rng.randrange(1, 11), width - 1)
            draw.line((x, y, tip, y), fill=color)
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)


def outline(y, x, z, width, depth, corner):
    return [(x + u, y, z + v) for u, v in perimeter(width, depth, corner)]


def wall(model, mat, rings):
    for lower, upper in pairwise(rings):
        for i in range(len(lower)):
            j = (i + 1) % len(lower)
            model.quad(mat, [lower[i], upper[i], upper[j], lower[j]])


def deck(model, rail, bead, top):
    profile = [
        (.708, .854, .419, .028),
        (.718, .876, .448, .035),
        (.737, .884, .454, .037),
        (TOP_Y, .865, .432, .033),
    ]
    rings = [outline(y, 0, CENTRE_Z, w, d, c) for y, w, d, c in profile]
    wall(model, rail, rings[:3])
    wall(model, bead, rings[2:])
    cap = rings[-1]
    centre = (0, TOP_Y, CENTRE_Z)
    for i in range(0, len(cap), 2):
        corners = [centre, cap[(i + 2) % len(cap)], cap[i + 1], cap[i]]
        model.faces[top].append([
            (p, (0, 1, 0), (1, 0, 0, -1), (p[0] / .865 + .5, (p[2] - CENTRE_Z) / .432 + .5))
            for p in corners
        ])
    for i in range(0, len(rings[0]), 2):
        bottom = rings[0]
        model.quad(rail, [(0, .708, CENTRE_Z), bottom[i], bottom[i + 1], bottom[(i + 2) % len(bottom)]])


def leg(model, grain, foot, x, z):
    profile = [
        (0, .027, .027, .005),
        (.016, .033, .033, .006),
        (.046, .033, .033, .006),
        (.055, .039, .039, .007),
        (.547, .046, .046, .008),
        (.581, .051, .051, .009),
        (.715, .052, .052, .007),
    ]
    rings = [outline(y, x * (1.021 - .021 * y / .715), z * (1.066 - .066 * y / .715), w, d, c)
             for y, w, d, c in profile]
    wall(model, foot, rings[:3])
    wall(model, grain, rings[2:])


def drawer_box(model, frame, grain, x, width, height):
    low, high = .654 - height / 2, .654 + height / 2
    model.box(frame, (x, .654, -.134), (width + .018, height + .018, .066))
    model.box(grain, (x, .654, -.177), (width, height, .025))
    model.box(frame, (x, low + .005, -.190), (width - .017, .010, .008))
    model.box(frame, (x, high - .005, -.190), (width - .017, .007, .008))


def bail(model, brass, dark, centre, span):
    """Two pins and a dropped oval handle, with enough depth for a finger."""
    for x in (centre - span / 2, centre + span / 2):
        model.box(dark, (x, .665, -.189), (.022, .032, .014))
        model.box(brass, (x, .662, -.201), (.012, .014, .022))
    def ring(x, y, z):
        return [(x, y + .0058 * cos(tau * j / 8), z + .0058 * sin(tau * j / 8)) for j in range(8)]
    rings = [ring(centre + dx * span / 2, y, z) for dx, y, z in [
        (-1., .662, -.209), (-.92, .647, -.217), (-.69, .638, -.221),
        (-.29, .634, -.222), (.29, .634, -.222), (.69, .638, -.221),
        (.92, .647, -.217), (1., .662, -.209),
    ]]
    for left, right in pairwise(rings):
        for i in range(len(left)):
            j = (i + 1) % len(left)
            model.quad(brass, [right[i], left[i], left[j], right[j]])


def build_study(folder):
    model = Model("highstreet80-window-study", folder)
    top = model.material("Book-matched walnut and flush leather centre", (1, 1, 1), .48,
                         base="desk-veneer.jpg")
    grain = model.material("Oiled walnut with aged wood grain", (1, 1, 1), .54, base="desk-grain.jpg")
    edge = model.material("Worn walnut edge bead", (.34, .205, .115), .47)
    frame = model.material("Dark walnut joints and apron returns", (.24, .14, .071), .59)
    dark = model.material("Tarnished bronze fittings and shoes", (.18, .133, .071), .56, .57)
    brass = model.material("Satin aged brass bail handles", (.59, .43, .23), .44, .58)
    ivory = model.material("Faded bone inlay and narrow drawer index", (.68, .55, .35), .63)

    deck(model, grain, edge, top)
    for x in (-.369, .369):
        for z in (-.157, .164):
            leg(model, grain, dark, x, z)
        model.box(grain, (x, .640, .017), (.043, .121, .298))
        model.box(edge, (x * 1.04, .612, .017), (.013, .014, .269))
        model.box(dark, (x, .209, .169), (.071, .045, .035))
    model.box(frame, (0, .235, .164), (.744, .062, .026))
    model.box(grain, (0, .661, .165), (.751, .104, .046))

    model.box(frame, (0, .651, -.159), (.751, .110, .037))
    model.box(edge, (0, .610, -.181), (.731, .014, .025))
    drawer_box(model, frame, grain, -.122, .459, .076)
    drawer_box(model, frame, grain, .243, .234, .076)
    bail(model, brass, dark, -.122, .136)
    bail(model, brass, dark, .243, .086)
    for x in (-.317, .316):
        model.box(ivory, (x, .655, -.191), (.012, .041, .007))
    model.box(dark, (.243, .681, -.193), (.014, .011, .009))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="highstreet80-study-") as temporary:
        folder = Path(temporary)
        texture_inputs(folder)
        build_study(folder).write(args.output)


if __name__ == "__main__":
    main()
