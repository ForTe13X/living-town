"""Build the original batched habitat cover meshes for v135.

HC35 starts with the magic and four byte counts for kinds, variants, levels,
and vertex stride. For each kind, variant, then Near/Mid level, the file
contains a little-endian u16 triangle count and three 12-byte vertices per
triangle. Each vertex contains XYZ millimetres (3 i16), a unit normal (3 i8
scaled by 127), and linear RGB (3 u8). +Y is up and the fitted ground is Y=0.
"""

import argparse
from math import cos, hypot, pi, sin, sqrt, tau
from pathlib import Path
from random import Random
from struct import pack


ROOT = Path(__file__).resolve().parents[2]
TURN = 2.399963229728653
VARIANTS = 3
LODS = 2
RADIUS_MM = 310


def add(a, b):
    return tuple(x + y for x, y in zip(a, b, strict=True))


def scale(a, factor):
    return tuple(x * factor for x in a)


def axis(angle):
    return cos(angle), 0, sin(angle)


def mix(a, b, weight):
    return add(scale(a, 1 - weight), scale(b, weight))


def tint(rgb, value):
    return tuple(min(1, max(0, c * value)) for c in rgb)


class Plant:
    def __init__(self):
        self.vertices = []

    def face(self, points, colours):
        points = [tuple(round(c * 1000) for c in p) for p in points]
        a, b, c = points
        ux, uy, uz = add(b, scale(a, -1))
        vx, vy, vz = add(c, scale(a, -1))
        normal = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx)
        magnitude = sqrt(sum(c * c for c in normal))
        if magnitude == 0:
            return
        if normal[1] < 0:
            points[1], points[2] = points[2], points[1]
            colours = colours[0], colours[2], colours[1]
            normal = scale(normal, -1)
        direction = tuple(round(c * 127 / magnitude) for c in normal)
        self.vertices.extend(
            (point, direction, tuple(round(c * 255) for c in colour))
            for point, colour in zip(points, colours, strict=True)
        )

    def ribbon(self, centers, widths, across, colours):
        sides = [(add(p, scale(across, -w)), add(p, scale(across, w)))
                 for p, w in zip(centers, widths, strict=True)]
        for i, ((a, b), (c, d)) in enumerate(zip(sides, sides[1:])):
            low, high = colours[i:i + 2]
            self.face((a, b, c), (tint(low, .94), low, tint(high, .93)))
            self.face((c, b, d), (tint(high, .93), low, tint(high, 1.06)))

    def encode(self, max_height):
        count = len(self.vertices) // 3
        assert 0 < count < 180
        assert min(p[1] for p, _, _ in self.vertices) == 0
        assert all(0 <= p[1] <= max_height and hypot(p[0], p[2]) <= RADIUS_MM
                   for p, _, _ in self.vertices)
        return pack("<H", count) + b"".join(
            pack("<3h3b3B", *point, *direction, *colour)
            for point, direction, colour in self.vertices
        )


def sweep(plant, root, angle, reach, rise, width, shades, near, drop):
    direction = axis(angle)
    across = axis(angle + pi / 2)

    def point(distance, height):
        return add(add(root, scale(direction, distance * reach)), (0, rise * height, 0))

    if near:
        centers = [root, point(.21, .57), point(.59, 1), point(1, 1 - drop)]
        widths = [width * .48, width, width * .63, 0]
        colours = [shades[0], shades[1], tint(shades[1], 1.1), shades[2]]
    else:
        centers = [root, point(.43, .86), point(1, 1 - drop)]
        widths = [width * .6, width * 1.10, 0]
        colours = shades
    plant.ribbon(centers, widths, across, colours)


def blade_colours(root, blade, tip, shift):
    return tint(root, shift), tint(blade, shift), tint(tip, shift)


def low_dry_leaves(plant, rng, variant, near, straw, shades):
    """Interleave bent basal blades from several small rooted crowns."""
    if straw:
        counts = (9, 8, 9) if near else (6, 5, 6)
    else:
        counts = (13, 14, 12) if near else (9, 9, 9)
    for i in range(counts[variant]):
        heading = i * TURN + variant * .62 + rng.uniform(-.23, .23)
        if straw:
            heading += .44 * sin(heading - variant)
        crown = scale(axis(heading - .58 + (i % 3) * .47), rng.uniform(.022, .083))
        direction = axis(heading)
        length = rng.uniform(.119, .199)
        width = rng.uniform(.015, .025 if straw else .031)
        rise = rng.uniform(.025, .053) if straw else rng.uniform(.038, .083)
        center = add(add(crown, scale(direction, length * .48)), (0, rise, 0))
        tip = add(add(crown, scale(direction, length)), (0, rise * rng.uniform(.09, .42), 0))
        leaf_tones = blade_colours(*shades, shift=rng.uniform(.84, 1.13))
        plant.ribbon([crown, center, tip], [width * .58, width, 0],
                     axis(heading + pi / 2), leaf_tones)


def bunchgrass(rng, variant, near):
    plant = Plant()
    root = (.121, .175, .065)
    body = [(.243, .310, .117), (.218, .312, .155), (.263, .303, .144)][variant]
    tip = [(.435, .379, .172), (.332, .393, .212), (.412, .373, .227)][variant]
    count = [15, 13, 12][variant] if near else [8, 7, 7][variant]
    for i in range(count):
        direction = i * TURN + rng.uniform(-.26, .26)
        xz = rng.uniform(.007, .052)
        off = scale(axis(direction + rng.uniform(-.45, .45)), xz)
        if variant == 0:
            reach, height = rng.uniform(.115, .231), rng.uniform(.11, .229)
        elif variant == 1:
            reach, height = rng.uniform(.082, .194), rng.uniform(.155, .294)
        else:
            reach, height = rng.uniform(.131, .236), rng.uniform(.101, .223)
            direction = .47 + sin(direction) * .97
        width = rng.uniform(.010, .018)
        shades = blade_colours(root, body, tip, rng.uniform(.74, 1.22))
        sweep(plant, off, direction, reach, height, width, shades, near, rng.uniform(.05, .30))
    skirts = [
        ((.147, .209, .067), (.247, .320, .132), (.331, .355, .167)),
        ((.132, .211, .089), (.239, .326, .174), (.356, .392, .233)),
        ((.157, .203, .073), (.269, .312, .155), (.395, .388, .225)),
    ]
    low_dry_leaves(plant, rng, variant, near, False, skirts[variant])
    return plant


def straw(rng, variant, near):
    plant = Plant()
    root = (.199, .172, .079)
    body = [(.318, .274, .139), (.365, .306, .175), (.296, .286, .174)][variant]
    tip = [(.461, .381, .207), (.512, .422, .269), (.407, .365, .244)][variant]
    for i in range([10, 12, 9][variant] if near else 6):
        direction = i * TURN + rng.uniform(-.33, .33)
        if variant == 1:
            direction = .90 + sin(direction) * .79
        off = scale(axis(direction), rng.uniform(.015, .064))
        length = rng.uniform(.103, .226)
        rise = rng.uniform(.042, .087 if variant == 1 else .149)
        shades = blade_colours(root, body, tip, rng.uniform(.75, 1.19))
        sweep(plant, off, direction, length, rise, rng.uniform(.008, .014),
              shades, near, rng.uniform(.38, .78))
    skirts = [
        ((.196, .146, .054), (.308, .227, .106), (.483, .387, .204)),
        ((.216, .167, .070), (.346, .264, .134), (.501, .407, .239)),
        ((.181, .146, .071), (.287, .236, .122), (.462, .388, .221)),
    ]
    low_dry_leaves(plant, rng, variant, near, True, skirts[variant])
    return plant


def frond(plant, root, direction, reach, height, colours, near, variant):
    forward, across = axis(direction), axis(direction + pi / 2)

    def rachis(t):
        rise = height * (1.68 * t - .81 * t * t)
        bend = reach * t * (.69 + .31 * t)
        return add(add(root, scale(forward, bend)), (0, rise, 0))

    steps = [.0, .31, .64, 1.] if near else [.0, .50, 1.]
    spine = [rachis(t) for t in steps]
    plant.ribbon(spine, [.007 * (1 - t) for t in steps], across,
                 [mix(colours[0], colours[2], t) for t in steps])
    for t in ([.24, .38, .52, .65, .77, .89] if near else [.29, .54, .79]):
        width = (1.07 - .72 * t) * (.93 + .10 * variant)
        radius = min(.079, reach * .46) * width
        leaf_colour = mix(colours[1], colours[2], t)
        for side in (-1, 1):
            at = rachis(min(.98, t + .018 * side))
            lobe = add(scale(across, side * radius), scale(forward, radius * .53))
            end = add(add(at, lobe), (0, .010 * (1 - t), 0))
            edge = add(add(at, scale(lobe, .49)), scale(forward, -.024 * width))
            if near:
                outside = add(add(at, scale(lobe, .42)), scale(forward, .033 * width))
                plant.face((at, edge, end), (colours[0], tint(leaf_colour, .88), leaf_colour))
                plant.face((at, end, outside), (colours[0], leaf_colour, tint(leaf_colour, 1.14)))
            else:
                root_colour = mix(colours[0], leaf_colour, .45)
                plant.face((at, edge, end), (root_colour, leaf_colour, tint(leaf_colour, 1.08)))


def fern(rng, variant, near):
    plant = Plant()
    shadows = (.096, .184, .061)
    sides = [(.142, .314, .096), (.198, .354, .116), (.126, .280, .107)][variant]
    tips = [(.280, .445, .157), (.321, .450, .152), (.220, .390, .153)][variant]
    count = [5, 5, 4][variant] if near else [3, 4, 3][variant]
    for i in range(count):
        heading = i * tau / count + rng.uniform(-.28, .28)
        reach = rng.uniform(.171, .262) * [.94, 1, .91][variant]
        height = rng.uniform(.190, .342) * [1, 1.36, .97][variant]
        root = scale(axis(heading), rng.uniform(.003, .021))
        shades = blade_colours(shadows, sides, tips, rng.uniform(.83, 1.07))
        frond(plant, root, heading, reach, height, shades, near, variant)
    return plant


def scattered_leaf(plant, root, direction, length, width, near, colour, variant):
    along, side = axis(direction), axis(direction + pi / 2)
    outline = [(-1, 0, 0), (-.43, -.58, .006), (.25, -.91, .009), (1, 0, .010),
               (.20, .80, .007), (-.55, .67, .004)] if near else [
                   (-1, 0, 0), (-.16, -.81, .008), (1, 0, .010), (-.10, .78, .006)]
    if near and variant == 0:
        outline.insert(3, (.58, -.42, .013))
        outline.insert(6, (.57, .39, .011))
    mid = add(root, (0, .014 + length * .11, 0))
    rim = [add(add(add(root, scale(along, x * length)), scale(side, z * width)), (0, y, 0))
           for x, z, y in outline]
    for i, (a, b) in enumerate(zip(rim, rim[1:] + rim[:1], strict=True)):
        tone = .83 + i % 4 * .09
        plant.face((a, mid, b), (tint(colour, tone), tint(colour, 1.14), tint(colour, tone + .06)))


def leaf_litter(rng, variant, near):
    plant = Plant()
    hues = [
        [(.324, .179, .074), (.420, .239, .084), (.289, .186, .090)],
        [(.404, .256, .142), (.327, .243, .127), (.350, .277, .122)],
        [(.273, .136, .083), (.364, .188, .094), (.296, .180, .122)],
    ][variant]
    for i in range([9, 8, 11][variant] if near else 4):
        spread = rng.uniform(.026, .209)
        root = scale(axis(i * TURN + rng.uniform(-.29, .29)), spread)
        length = rng.uniform(.032, .077)
        width = length * [.67, .37, .57][variant] * rng.uniform(.77, 1.08)
        colour = tint(hues[i % len(hues)], rng.uniform(.76, 1.22))
        scattered_leaf(plant, root, rng.uniform(0, tau), length, width, near, colour, variant)
    return plant


def moss(rng, variant, near):
    plant = Plant()
    shade = [(.173, .251, .076), (.216, .276, .087), (.119, .203, .079)][variant]
    ridges = [(.264, .345, .107), (.329, .375, .112), (.213, .300, .107)][variant]
    count = [11, 9, 12][variant] if near else 5
    for i in range(count):
        direction = i * TURN + rng.uniform(-.22, .22)
        root = scale(axis(direction), rng.uniform(.019, .224 - variant * .009))
        size = rng.uniform(.028, .067)
        sides = 7 if near else 5
        rim = [add(root, scale(axis(direction + k * tau / sides), size * rng.uniform(.73, 1.16)))
               for k in range(sides)]
        crest = add(root, (0, rng.uniform(.015, .043), 0))
        for j, (a, b) in enumerate(zip(rim, rim[1:] + rim[:1], strict=True)):
            lower = tint(shade, rng.uniform(.75, 1.09))
            high = tint(ridges, 1.04 if j % 2 else .89)
            plant.face((a, b, crest), (lower, lower, high))
    return plant


def sedge(rng, variant, near):
    plant = Plant()
    root = (.085, .177, .073)
    body = [(.177, .319, .130), (.204, .347, .146), (.153, .290, .133)][variant]
    tip = [(.279, .387, .175), (.301, .427, .218), (.204, .373, .204)][variant]
    count = [10, 13, 11][variant] if near else [6, 7, 6][variant]
    for i in range(count):
        heading = i * TURN + rng.uniform(-.17, .17)
        reach = rng.uniform(.109, .254)
        height = rng.uniform(.142, .336) * [1, 1.12, .91][variant]
        off = scale(axis(heading + .44), rng.uniform(.013, .036))
        shade = blade_colours(root, body, tip, rng.uniform(.81, 1.16))
        sweep(plant, off, heading, reach, height, rng.uniform(.011, .019),
              shade, near, rng.uniform(.19, .48))
    return plant


def seed_cluster(plant, top, angle, size, green, brown):
    n = axis(angle)
    s = axis(angle + pi / 2)
    a = add(top, (0, .023, 0))
    b = add(top, scale(n, .012))
    c = add(top, scale(s, size))
    d = add(top, scale(s, -size))
    lower = add(top, (0, -.025, 0))
    plant.face((lower, c, b), (green, brown, tint(brown, 1.20)))
    plant.face((lower, b, d), (green, tint(brown, 1.20), brown))
    plant.face((b, c, a), (tint(brown, 1.20), brown, tint(brown, .88)))
    plant.face((b, a, d), (tint(brown, 1.20), tint(brown, .88), brown))


def rush(rng, variant, near):
    plant = Plant()
    base = (.113, .207, .087)
    pith = [(.197, .306, .161), (.176, .288, .161), (.225, .330, .167)][variant]
    tip = [(.314, .383, .222), (.348, .376, .223), (.359, .414, .221)][variant]
    head = [(.377, .244, .100), (.316, .215, .126), (.412, .268, .133)][variant]
    count = [9, 7, 8][variant] if near else [5, 4, 5][variant]
    for i in range(count):
        angle = i * TURN + rng.uniform(-.28, .28)
        root = scale(axis(angle + .62), rng.uniform(.030, .131))
        height = rng.uniform(.247, [.517, .449, .505][variant])
        lean = rng.uniform(.026, [.119, .149, .105][variant])
        n = axis(angle)
        mid = add(add(root, scale(n, lean * .39)), (0, height * .66, 0))
        end = add(add(root, scale(n, lean)), (0, height, 0))
        width = rng.uniform(.0054, .0089)
        tones = blade_colours(base, pith, tip, rng.uniform(.89, 1.11))
        for turn in ([0, pi / 2] if near else [0]):
            plant.ribbon([root, mid, end], [width * .9, width, 0], axis(angle + turn), tones)
        if i % 2 == 0:
            center = mix(mid, end, .78)
            seed_cluster(plant, center, angle, width * 1.34, pith, head)
    return plant


KINDS = (
    ("Bunchgrass", bunchgrass, 300),
    ("Straw", straw, 150),
    ("Fern", fern, 420),
    ("LeafLitter", leaf_litter, 33),
    ("Moss", moss, 45),
    ("Sedge", sedge, 390),
    ("Rush", rush, 550),
)


def build():
    data = bytearray(b"HC35" + bytes((len(KINDS), VARIANTS, LODS, 12)))
    for i, (name, generator, max_height) in enumerate(KINDS):
        counts = []
        for variant in range(VARIANTS):
            pair = []
            for lod in range(LODS):
                rng = Random(0xC037A5 + i * 1807 + variant * 251)
                prototype = generator(rng, variant, lod == 0)
                data.extend(prototype.encode(max_height))
                pair.append(len(prototype.vertices) // 3)
            assert pair[0] > pair[1]
            counts.append(tuple(pair))
        print(name, counts)
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    default = ROOT / "assets/kits/geometry/habitat-cover-v135.bin"
    parser.add_argument("--output", type=Path, default=default)
    output = parser.parse_args().output
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(build())
    print(f"{output.name}  {output.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
