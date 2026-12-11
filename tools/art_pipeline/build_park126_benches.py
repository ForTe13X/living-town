"""Build the compact and civic park benches in signed one-metre footprints.

The seat faces local +Z and its board surfaces are 0.470 m above the ground.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_industrial123_racks import texture


SEAT = .470


def finishes(folder):
    texture(folder, "painted-pine.jpg", (74, 119, 98), "wood", 126173)
    texture(folder, "amber-oak.jpg", (169, 126, 80), "wood", 126175)
    texture(folder, "cast-graphite.jpg", (70, 86, 85), "metal", 126179)
    for name, rough, metal in (("timber", 171, 0), ("cast", 136, 165)):
        image = Image.new("RGB", (192, 112))
        rng = Random(126211 + metal)
        for y in range(image.height):
            for x in range(image.width):
                wear = round(8 * sin(x / 27 + y / 17) + 3 * cos(y / 9))
                image.putpixel((x, y), (255, rough + wear + rng.randrange(-4, 5), metal))
        image.save(folder / f"{name}-arm.png")


def slat(model, mat, center, size, bevel):
    x, y, z = center
    half_x, half_y, half_z = (dimension / 2 for dimension in size)
    rings = []
    for level, inset in [
        (y - half_y, bevel), (y - half_y + bevel, 0),
        (y + half_y - bevel, 0), (y + half_y, bevel),
    ]:
        u, v = half_x - inset, half_z - inset
        rings.append([(x - u, level, z - v), (x - u, level, z + v),
                      (x + u, level, z + v), (x + u, level, z - v)])
    for a, b in pairwise(rings):
        for i in range(4):
            j = (i + 1) % 4
            model.quad(mat, [a[i], a[j], b[j], b[i]])
    model.quad(mat, rings[-1])
    model.quad(mat, list(reversed(rings[0])))


def compact(folder):
    model = Model("park126-bench-timber", folder)
    wood = model.material("Weathered green painted timber", (1, 1, 1), .89, .0,
                          base="painted-pine.jpg", arm="timber-arm.png")
    rail = model.material("Jade painted hardware", (.165, .289, .221), .67, .20)
    dark = model.material("Dark recessed joints", (.082, .124, .105), .81)
    brass = model.material("Burnished fastening plates", (.52, .42, .27), .58, .32)

    for x in (-.356, .356):
        for z in (-.147, .139):
            model.box(dark, (x, .014, z), (.078, .028, .072))
            slat(model, wood, (x, .215, z), (.062, .393, .067), .005)
        model.box(rail, (x, .376, -.006), (.075, .057, .391))
        slat(model, wood, (x, .581, -.174), (.060, .354, .059), .006)
        slat(model, wood, (x, .602, .016), (.054, .035, .319), .005)
        model.box(brass, (x, .560, .130), (.030, .061, .026))
    slat(model, wood, (0, .270, .150), (.728, .072, .037), .005)
    for z in (-.138, -.047, .044, .135):
        slat(model, wood, (0, SEAT - .021, z), (.852, .042, .083), .004)
        for x in (-.348, .348):
            model.box(brass, (x, .467, z), (.012, .006, .013))
    for y, z, h in ((.624, -.166, .071), (.715, -.185, .071)):
        slat(model, wood, (0, y, z), (.842, h, .037), .005)
        for x in (-.345, .345):
            model.box(rail, (x, y, z + .020), (.016, .013, .004))
    return model


def forged_arc(model, cast, x, points, radius):
    for a, b in pairwise(points):
        rod(model, cast, (x, *a), (x, *b), radius, radius, 12)


def civic(folder):
    model = Model("park126-bench-civic", folder)
    oak = model.material("Warm thermally treated oak slats", (1, 1, 1), .82, .0,
                          base="amber-oak.jpg", arm="timber-arm.png")
    cast = model.material("Graphite cast frame with mottled patina", (1, 1, 1), .73, .80,
                           base="cast-graphite.jpg", arm="cast-arm.png")
    shadow = model.material("Dark casting recess", (.086, .116, .111), .58, .36)
    bolt = model.material("Bronze capped bolts", (.54, .46, .29), .55, .54)

    for x in (-.401, .401):
        for z in (-.185, .187):
            model.box(cast, (x, .012, z), (.082, .024, .084))
            model.box(bolt, (x, .028, z), (.027, .009, .020))
        forged_arc(model, cast, x, [(.024, .187), (.207, .169), (.334, .141), (.423, .158)], .028)
        forged_arc(model, cast, x, [(.024, -.185), (.248, -.167), (.446, -.152),
                                     (.642, -.190), (.821, -.215)], .027)
        forged_arc(model, cast, x, [(.426, .132), (.537, .152), (.608, .123),
                                     (.641, .013), (.638, -.141), (.615, -.175)], .021)
        forged_arc(model, cast, x, [(.249, -.164), (.343, -.094), (.327, .006),
                                     (.273, .044), (.245, .010)], .015)
        model.box(shadow, (x, .404, -.003), (.057, .056, .397))
        model.box(bolt, (x, .641, -.139), (.030, .010, .077))
    model.box(cast, (0, .300, -.143), (.824, .054, .055))
    for z in (-.151, -.073, .005, .083, .161):
        slat(model, oak, (0, SEAT - .019, z), (.916, .038, .070), .004)
        for x in (-.390, .390):
            model.box(bolt, (x, .467, z), (.013, .006, .013))
    for y, z in ((.596, -.167), (.685, -.183), (.775, -.201)):
        slat(model, oak, (0, y, z), (.928, .073, .038), .005)
        for x in (-.393, .393):
            model.box(bolt, (x, y, z + .020), (.013, .013, .004))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="park-bench-finishes-") as temp:
        folder = Path(temp)
        finishes(folder)
        for model in (compact(folder), civic(folder)):
            model.write(output)


if __name__ == "__main__":
    main()