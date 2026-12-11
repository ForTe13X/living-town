"""Build original fitted kitchen accents and thin glazed backsplash overlays."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_houseplants import leaf
from build_living128_decor import substrate
from build_parlor_seating import circle_part


def textured(model, name, roughness, metallic=0.0):
    return model.material(name, (1, 1, 1), roughness, metallic, base=f"{name}.jpg")


def finish_maps(folder):
    for name, tone, seed, detail in [
        ("endgrain", (167, 111, 59), 529, lambda x, y: 7 * sin(x / 7 + sin(y / 23))),
        ("flax", (187, 180, 151), 489, lambda x, y: 6 * sin(x * 2.15) + 5 * cos(y * 2.45)),
        ("terracotta", (167, 95, 63), 291, lambda x, y: 3 * sin(y * .58 + sin(x / 8))),
        ("petrol-enamel", (65, 104, 96), 905, lambda x, y: 2 * cos(x / 13) + 2 * sin(y / 9)),
        ("brass", (180, 138, 74), 139, lambda x, y: 5 * cos(y * 2.13 + sin(x / 37))),
        ("washed-oak", (179, 145, 103), 572, lambda x, y: 5 * cos(y * .72 + sin(x / 24))),
    ]:
        substrate((224, 112), tone, seed, detail).save(
            folder / f"{name}.jpg", quality=93, subsampling=0
        )


def disc(model, material, x, y, squash, profiles):
    """Turn a wall-facing rim about -Z, with an exposed glazed front basin."""
    count = 24

    def ring(z, radius):
        return [
            (x + radius * cos(2 * pi * i / count) * squash,
             y + radius * sin(2 * pi * i / count), z)
            for i in range(count)
        ]

    rims = [ring(z, radius) for z, radius in profiles]
    for a, b in pairwise(rims):
        for i in range(count):
            j = (i + 1) % count
            model.quad(material, [a[i], b[i], b[j], a[j]])
    for i in range(0, count, 2):
        front = rims[-1]
        model.quad(material, [(x, y, front[0][2]), front[(i + 2) % count],
                              front[i + 1], front[i]])


def pin(model, material, x, y):
    model.box(material, (x, y, -.008), (.050, .063, .016))
    rod(model, material, (x, y, -.015), (x, y, -.052), .011, .011, 10)


def shelf(model, oak, brackets, width, y):
    model.box(oak, (0, y - .013, -.068), (width, .026, .136))
    model.box(oak, (0, y - .021, -.134), (width - .018, .015, .014))
    for x in (-.259, .259):
        model.box(brackets, (x, y - .054, -.007), (.044, .091, .014))
        rod(model, brackets, (x, y - .079, -.016), (x, y - .025, -.099), .009, .009, 8)


def towel(model, cloth, stitch, x, y, z):
    model.materials[cloth]["doubleSided"] = True
    columns = [-.066, -.048, -.029, -.009, .012, .030, .048, .066]
    folds = [0, .009, -.004, .010, -.007, .009, -.005, 0]
    for index, (left, right) in enumerate(pairwise(columns)):
        a, b = folds[index:index + 2]
        model.quad(cloth, [(x + right, y - .171, z + b),
                           (x + left, y - .174, z + a),
                           (x + left * .70, y, z + .021),
                           (x + right * .70, y, z + .021)],
                   (index / 7, 0, (index + 1) / 7, 1))
        model.quad(stitch, [(x + right, y - .162, z + b - .001),
                            (x + left, y - .165, z + a - .001),
                            (x + left, y - .153, z + a - .001),
                            (x + right, y - .150, z + b - .001)])


def utensil_rail(folder):
    model = Model("kitchen129-wall-utensil-rail", folder)
    brass = textured(model, "brass", .48, .56)
    oak = textured(model, "endgrain", .66)
    dark = textured(model, "petrol-enamel", .52, .13)
    flax = textured(model, "flax", .89)
    stitch = model.material("Indigo woven hem", (.14, .25, .27), .87)
    steel = model.material("Satin utensil steel", (.55, .60, .56), .45, .61)
    model.box(dark, (0, .120, -.010), (.735, .088, .020))
    for x in (-.322, .322):
        pin(model, brass, x, .120)
    rod(model, brass, (-.346, .120, -.052), (.346, .120, -.052), .012, .012, 12)

    # One well-used peel-shaped board, a steel ladle and a slotted turner.
    for x in (-.212, -.026, .096):
        rod(model, brass, (x, .120, -.055), (x, .067, -.063), .007, .006, 10)
    disc(model, oak, -.212, -.099, .68, [
        (-.041, .130), (-.073, .130), (-.079, .121),
    ])
    rod(model, oak, (-.212, -.012, -.061), (-.212, .073, -.061), .020, .018, 10)
    rod(model, steel, (-.026, .071, -.069), (-.026, -.135, -.073), .008, .008, 10)
    disc(model, steel, -.026, -.164, .82, [
        (-.068, .028), (-.093, .045), (-.097, .043), (-.078, .023),
    ])
    rod(model, oak, (.096, .071, -.073), (.096, -.103, -.084), .010, .009, 10)
    for x in (.063, .089, .115):
        model.box(steel, (x, -.154, -.086), (.014, .108, .011))
    for y in (-.104, -.205):
        model.box(steel, (.089, y, -.086), (.074, .011, .011))
    rod(model, brass, (.198, .103, -.052), (.323, .103, -.052), .008, .008, 10)
    towel(model, flax, stitch, .260, .112, -.086)
    return model


def ceramics(folder):
    model = Model("kitchen129-wall-ceramics", folder)
    oak = textured(model, "washed-oak", .58)
    brass = textured(model, "brass", .49, .52)
    glaze = textured(model, "petrol-enamel", .37, .06)
    cream = model.material("Warm white porcelain", (.83, .80, .67), .34)
    blue = model.material("Sea-green reactive glaze", (.22, .44, .41), .41)
    clay = textured(model, "terracotta", .48)
    shelf(model, oak, brass, .744, -.171)
    for x in (-.281, -.099, .091):
        rod(model, brass, (x, -.162, -.123), (x, -.034, -.123), .005, .005, 8)
    plates = [
        (-.191, -.042, .126, blue, -.039),
        (-.008, -.059, .109, cream, -.058),
        (.125, -.078, .092, glaze, -.074),
    ]
    for x, y, r, material, z in plates:
        disc(model, material, x, y, .91, [
            (z + .010, r * .72), (z - .007, r), (z - .016, r * .98),
            (z - .018, r * .90), (z - .004, r * .62),
        ])
    for y, r, material in [(-.171, .052, clay), (-.139, .049, blue), (-.108, .046, cream)]:
        circle_part(model, material, (.262, y, -.073), [
            (0, r * .65, r * .65), (.022, r, r), (.037, r, r),
            (.037, r - .004, r - .004), (.018, r * .58, r * .58),
        ], 20)
    return model


def herb_ledge(folder):
    model = Model("kitchen129-wall-herb-ledge", folder)
    oak = textured(model, "washed-oak", .57)
    enamel = textured(model, "petrol-enamel", .50)
    terracotta = textured(model, "terracotta", .77)
    ivory = model.material("Cream pantry crock glaze", (.80, .75, .58), .33)
    soil = model.material("Moist potting soil", (.12, .083, .058), .92)
    green = model.material("Deep basil", (.19, .37, .16), .63)
    light = model.material("Basil growth tips", (.32, .48, .18), .56)
    for foliage in (green, light):
        model.materials[foliage]["doubleSided"] = True
    shelf(model, oak, enamel, .692, -.166)
    for x, size in [(-.214, .053), (-.067, .046)]:
        z = -.071
        circle_part(model, terracotta, (x, -.166, z), [
            (0, size * .64, size * .64), (.061, size * .93, size * .93),
            (.070, size, size), (.080, size * .98, size * .98),
        ], 20)
        circle_part(model, soil, (x, -.086, z), [(0, size * .88, size * .88),
                                               (.003, size * .88, size * .88)], 20)
        for i in range(5):
            angle = i * 2.4
            h = .120 + .013 * (i % 3)
            top = (x + .013 * cos(angle), -.086 + h, z + .010 * sin(angle))
            rod(model, green, (x, -.086, z), top, .004, .0025, 7)
            for j in range(2):
                leaf(model, [light, green][j], (top[0], top[1] - .018 * j, top[2]),
                     angle + j * 1.75, .035 + .002 * i, .016, .006, .025)
    for x, r, height, color in [(.112, .047, .163, ivory), (.244, .049, .125, enamel)]:
        circle_part(model, color, (x, -.166, -.071), [
            (0, r * .81, r * .81), (.018, r, r), (height - .019, r, r),
            (height, r * .93, r * .93),
        ], 20)
        circle_part(model, oak, (x, -.166 + height - .006, -.071), [
            (0, r, r), (.010, r, r), (.016, r * .91, r * .91),
        ], 20)
    return model


def backsplash_maps(folder, name, base, joints, rows, columns, stagger):
    width, height = 480, 96
    rng = Random(129 + rows)
    shades = [[rng.randrange(-10, 11) for _ in range(columns)] for _ in range(rows)]
    diffuse, roughness, heights = [], [], []
    for y in range(height):
        row, v = divmod((y + .5) * rows / height, 1)
        shift = .5 if stagger and int(row) % 2 else 0
        for x in range(width):
            column, u = divmod((x + .5) * columns / width + shift, 1)
            dx = min(u, 1 - u) * width / columns
            dy = min(v, 1 - v) * height / rows
            d = sqrt(dx * dx + dy * dy) if dx < 1.55 and dy < 1.55 else min(dx, dy)
            t = max(0, min((d - 1.3) / 2.4, 1))
            glaze = t * t * (3 - 2 * t)
            ripple = 2.5 * sin(11 * u - 5 * v) + 1.0 * cos(29 * u + 8 * v)
            shade = shades[int(row)][int(column) % columns] + ripple
            diffuse.append(tuple(round(c + (g + shade - c) * glaze) for c, g in zip(joints, base)))
            roughness.append((round(220 + 35 * glaze), round(192 - 111 * glaze + ripple), 0))
            heights.append(.23 * glaze + .006 * ripple * glaze)
    normal = []
    for y in range(height):
        for x in range(width):
            dx = heights[y * width + (x - 1) % width] - heights[y * width + (x + 1) % width]
            dy = heights[((y + 1) % height) * width + x] - heights[((y - 1) % height) * width + x]
            length = sqrt(1 + dx * dx + dy * dy)
            normal.append(tuple(round(127.5 + 127.5 * c / length) for c in (dx, dy, 1)))
    for suffix, pixels in [("albedo", diffuse), ("orm", roughness), ("normal", normal)]:
        image = Image.new("RGB", (width, height))
        image.putdata(pixels)
        image.save(folder / f"{name}-{suffix}.png", optimize=True)


def backsplash(folder, name):
    model = Model(f"kitchen129-backsplash-{name}", folder)
    ceramic = model.material(
        f"{name.title()} glazed tile and mortar",
        (1, 1, 1), 1.0, 1.0,
        base=f"{name}-albedo.png",
        normal=f"{name}-normal.png",
        arm=f"{name}-orm.png",
    )
    # The old panel carries the backing. This overlay presents only its new -Z face.
    model.quad(ceramic, [(.499, -.085, -.002), (-.499, -.085, -.002),
                         (-.499, .085, -.002), (.499, .085, -.002)])
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="kitchen129-maps-") as temp:
        folder = Path(temp)
        finish_maps(folder)
        backsplash_maps(folder, "linen", (222, 212, 190), (152, 145, 132), 3, 6, True)
        backsplash_maps(folder, "sage", (128, 158, 143), (109, 116, 104), 2, 10, False)
        for model in (utensil_rail(folder), ceramics(folder), herb_ledge(folder),
                      backsplash(folder, "linen"), backsplash(folder, "sage")):
            model.write(output)


if __name__ == "__main__":
    main()
