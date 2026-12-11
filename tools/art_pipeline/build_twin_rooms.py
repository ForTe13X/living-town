"""Rebuild original paired motor-court beds, coverlets, centre tables and reading lamps."""

from argparse import ArgumentParser
from copy import deepcopy
from itertools import pairwise
from math import cos, exp, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_guest_rooms import legs, pull
from build_parlor_seating import circle_part, rounded
from guest_linen import cloth, turn_down_other_side
from PIL import Image, ImageDraw


def fabrics(folder):
    rand = Random(590071)
    size = 256
    # The repeat is hand-drawn in weave coordinates. The two dye lots share the jacquard loom.
    fabric = Image.new("RGB", (size, size), (190, 202, 190))
    draw = ImageDraw.Draw(fabric)
    for row in range(-1, 9):
        for col in range(-1, 9):
            x, y = col * 32 + (row % 2) * 16, row * 32
            draw.line(
                [(x - 5, y + 6), (x + 1, y), (x + 3, y - 6)],
                fill=(128, 159, 144),
                width=1,
            )
            for dx, dy in [(-3, 3), (1, -2), (4, -5)]:
                draw.polygon(
                    [
                        (x + dx - 3, y + dy - 3),
                        (x + dx + 1, y + dy - 2),
                        (x + dx + 2, y + dy + 1),
                    ],
                    fill=(156, 178, 155),
                )
            draw.line([(x - 9, y + 9), (x - 6, y + 10)], fill=(221, 216, 182), width=1)
    pixels = fabric.load()
    for y in range(size):
        for x in range(size):
            grain = (
                rand.uniform(-4, 4)
                + (3 if (x + y) % 4 == 0 else -1)
                + 1.6 * sin(x * 0.7)
            )
            pixels[x, y] = tuple(round(c + grain) for c in pixels[x, y])
    fabric.save(folder / "coverlet.jpg", quality=93, subsampling=0)
    grain = Image.new("RGB", (320, 192))
    draw = ImageDraw.Draw(grain)
    for y in range(192):
        for x in range(320):
            g = y + 2.8 * sin(x * 0.024 + y * 0.035) + 1.2 * sin(x * 0.04 - y * 0.11)
            n = (
                5.7 * sin(g * 0.27)
                + 4.6 * cos(g * 0.62)
                + 1.7 * sin(g * 2.4)
                + rand.uniform(-3, 3)
            )
            draw.point((x, y), fill=tuple(round(c + n) for c in (158, 120, 80)))
    grain.save(folder / "joinery.jpg", quality=92, subsampling=0)


def timber(m):
    return m.material("Quartered timber", (0.96, 0.95, 0.88), 0.50, base="joinery.jpg")


def variant(doc):
    # Skin the same physical pieces as a coherent second property collection.
    tones = {
        "Quartered timber": (0.79, 0.73, 0.68),
        "Jacquard sprigs": (0.44, 0.59, 0.619),
        "Wool foot blanket": (0.547, 0.391, 0.258),
        "Blanket damask stripe": (0.812, 0.669, 0.433),
        "Headboard panel": (0.332, 0.450, 0.449),
        "Fired glaze": (0.312, 0.504, 0.518),
    }
    alternate = deepcopy(doc["meshes"][0])
    for primitive in alternate["primitives"]:
        old = doc["materials"][primitive["material"]]
        tint = tones.get(old["name"])
        if tint is not None:
            mat = deepcopy(old)
            mat["pbrMetallicRoughness"]["baseColorFactor"] = [*tint, 1.0]
            mat["name"] += " / harbour collection"
            primitive["material"] = len(doc["materials"])
            doc["materials"].append(mat)
    doc["meshes"].append(alternate)
    doc["nodes"].append({"name": "Harbour collection", "mesh": 1})
    doc["scenes"].append({"name": "Harbour collection", "nodes": [1]})


def arched(m, mat, width, bottom, front, back, ridge, sections=22):
    """Thin shaped headboard panel, with individually fitted capped facets."""
    for i in range(sections):
        a, b = 2 * i / sections - 1, 2 * (i + 1) / sections - 1
        x, xx = a * width / 2, b * width / 2
        h, hh = ridge(a), ridge(b)
        m.quad(
            mat,
            [(xx, bottom, front), (x, bottom, front), (x, h, front), (xx, hh, front)],
        )
        m.quad(
            mat, [(x, bottom, back), (xx, bottom, back), (xx, hh, back), (x, h, back)]
        )
        m.quad(mat, [(x, h, front), (x, h, back), (xx, hh, back), (xx, hh, front)])


def frame(folder):
    m = Model("twin-frame", folder)
    oak = timber(m)
    dark = m.material("Recessed timber rail", (0.181, 0.120, 0.073), 0.63)
    panel = m.material("Headboard panel", (0.523, 0.429, 0.244), 0.81)
    brass = m.material("Oxidised brass", (0.56, 0.407, 0.223), 0.38, 0.51)
    stripe = m.material("Mattress welt", (0.699, 0.651, 0.536), 0.93)
    tick = m.material("Ivory mattress ticking", (0.85, 0.823, 0.724), 0.92)
    legs(m, oak, [-0.374, 0.374], [-0.798, 0.798], 0.308, 0.042)
    m.box(dark, (0, 0.265, -0.008), (0.814, 0.184, 1.74))
    for side in [-1, 1]:
        m.box(oak, (side * 0.420, 0.255, -0.012), (0.044, 0.149, 1.774))
        m.box(dark, (side * 0.442, 0.207, -0.012), (0.008, 0.013, 1.686))
        m.box(oak, (0, 0.265, side * 0.867), (0.840, 0.164, 0.037))
    rounded(m, tick, (0, 0.429, -0.013), (0.920, 0.230, 1.774), 0.045)
    for y in [0.349, 0.512]:
        for side in [-1, 1]:
            m.box(stripe, (side * 0.457, y, -0.013), (0.008, 0.009, 1.691))
    for x in [-0.424, 0.424]:
        m.box(oak, (x, 0.594, 0.902), (0.071, 0.902, 0.079))
        circle_part(
            m,
            brass,
            (x, 1.041, 0.901),
            [(0, 0.037, 0.038), (0.012, 0.033, 0.034), (0.020, 0.020, 0.022)],
            16,
        )
    crown = lambda x: 1.012 + 0.085 * cos(pi * x / 2) ** 2
    arched(m, oak, 0.842, 0.397, 0.870, 0.933, crown)
    arched(m, dark, 0.739, 0.656, 0.858, 0.868, lambda x: crown(x) - 0.055)
    arched(m, panel, 0.696, 0.680, 0.848, 0.858, lambda x: crown(x) - 0.079)
    for x in [-0.235, 0, 0.235]:
        h = crown(x / 0.37)
        m.box(brass, (x, h - 0.117, 0.844), (0.010, 0.029, 0.007))
    return m


def bedding(folder, used=False):
    m = Model("twin-" + ("used" if used else "made"), folder)
    sheet = m.material("Bleached cotton percale", (0.908, 0.885, 0.793), 0.965)
    pillow = m.material("Cream pillow linen", (0.956, 0.930, 0.852), 0.945)
    seam = m.material("Pillow and cuff stitching", (0.673, 0.629, 0.526), 0.901)
    jac = m.material(
        "Jacquard sprigs", (0.661, 0.666, 0.426), 0.90, base="coverlet.jpg"
    )
    wool = m.material("Wool foot blanket", (0.374, 0.419, 0.311), 0.97)
    band = m.material("Blanket damask stripe", (0.793, 0.708, 0.470), 0.94)

    # The working side is +X here. Reflection turns it towards each bed's real aisle.
    def surface(u, v):
        x = (u - 0.5) * 0.954
        selvedge = max(0.0, (abs(x) - 0.399) / 0.078)
        z = 0.835 - 1.704 * v
        wrinkle = (
            (0.018 * sin(v * 21 + u * 6) * exp(-(((v - 0.28) / 0.28) ** 2)))
            if used
            else 0.0
        )
        return x, 0.558 - 0.146 * selvedge**1.42 + wrinkle, z

    cloth(m, sheet, surface, 32, 34)

    def edge(u):
        if used:
            return 0.371 - 0.691 * max(u, 0.0) ** 2.5 + 0.050 * sin(3 * pi * u) * u
        return 0.370 + 0.009 * cos(pi * (u - 0.5))

    def quilt(u, v):
        x = (u - 0.5) * 0.968
        side = max(0, (abs(x) - 0.403) / 0.081)
        z = edge(u) * (1 - v) - 0.871 * v
        crown = 0.012 * (1 - (2 * u - 1) ** 2)
        fold = (
            0.034 * exp(-(((v - 0.12) / 0.17) ** 2)) * sin(14 * u + 9 * v) * u
            if used
            else 0.0
        )
        return (
            x,
            0.584 + crown - 0.173 * side**1.31 + fold + 0.006 * cos(23 * v + 6 * u),
            z,
        )

    cloth(m, jac, quilt, 42, 36)

    def cuff(u, v):
        x, y, z = quilt(u, 0.0)
        dz = 0.130 - 0.023 * u if used else 0.119
        return x, y + 0.009 + 0.022 * sin(v * pi), z - v * dz

    cloth(m, pillow, cuff, 38, 8)
    for s in [0.85, 0.93]:

        def stitch(u, v, start=s):
            x, y, z = cuff(u, start + 0.016 * v)
            return x, y + 0.002, z

        cloth(m, seam, stitch, 30, 1)

    def runner(u, v):
        x = (u - 0.5) * 0.969
        side = max(0, (abs(x) - 0.396) / 0.088)
        z = -0.404 - 0.329 * v + (0.025 * sin(6 * u + 1.0) if used else 0.0)
        return (
            x,
            0.613
            - 0.207 * side**1.23
            + 0.009 * sin(pi * v)
            + 0.009 * cos(11 * u + 3 * v),
            z,
        )

    cloth(m, wool, runner, 36, 18)
    for u, v in [(0.09, 0.031), (0.16, 0.062), (0.78, 0.062), (0.879, 0.030)]:

        def stripe(a, b, start=u, width=v):
            x, y, z = runner(a, start + width * b)
            return x, y + 0.003, z

        cloth(m, band, stripe, 32, 2)

    # A boxed pillow has an upholstered crown, piped envelope, and hem at one short end.
    def cushion(u, v):
        a, b = 2 * u - 1, 1 - 2 * v
        x = 0.360 * a * (1 - 0.080 * b**4)
        z = 0.181 * b * (1 - 0.076 * a**4)
        angle = -0.19 if used else 0.022
        sink = (
            0.049 * exp(-(((a - 0.14) / 0.36) ** 2) - (b / 0.51) ** 2) if used else 0.0
        )
        dome = 0.104 * (max(0, 1 - a * a) * max(0, 1 - b * b)) ** 0.70
        return (
            x * cos(angle) - z * sin(angle) + (0.039 if used else 0.0),
            0.594 + dome - sink,
            0.631 + x * sin(angle) + z * cos(angle) - (0.056 if used else 0.0),
        )

    cloth(m, pillow, cushion, 30, 20)
    for axis, side in [(0, 0), (0, 1), (1, 0), (1, 1)]:

        def welt(a, b, axis=axis, side=side):
            x, y, z = cushion(side, a) if axis == 0 else cushion(a, side)
            return x, y - 0.040 * b, z

        cloth(m, pillow, welt, 22, 3)

        def piping(a, b, axis=axis, side=side):
            uv = 0.017 + b * 0.015
            edge_uv = uv if side == 0 else 1 - uv
            x, y, z = cushion(edge_uv, a) if axis == 0 else cushion(a, edge_uv)
            return x, y + 0.0018, z

        cloth(m, seam, piping, 22, 1)
    return m


def bedside(folder, table):
    m = Model("twin-" + ("writing-table" if table else "nightstand"), folder)
    oak = timber(m)
    metal = m.material("Brushed brass", (0.610, 0.486, 0.300), 0.32, 0.63)
    dark = m.material("Drawer joint", (0.186, 0.141, 0.095), 0.68)
    w, d, h = (0.925, 0.602, 0.779) if table else (0.730, 0.570, 0.613)
    legs(
        m,
        oak,
        [-w * 0.399, w * 0.399],
        [-d * 0.375, d * 0.375],
        0.701 if table else 0.133,
        0.035,
    )
    # A flat load-bearing face matches both the finite stock and the lamp foot.
    m.box(oak, (0, h - 0.014, 0), (w, 0.028, d))
    m.box(dark, (0, h - 0.031, 0), (w - 0.014, 0.006, d - 0.014))
    m.box(oak, (0, h - 0.041, 0), (w - 0.023, 0.015, d - 0.023))
    for x in [-w * 0.444, w * 0.444]:
        m.box(
            oak,
            (x, 0.625 if table else 0.341, 0),
            (0.053, 0.187 if table else 0.439, d * 0.89),
        )
    if table:
        m.box(oak, (0, 0.631, d * 0.387), (w * 0.88, 0.188, 0.043))
        m.box(oak, (0, 0.207, d * 0.374), (w * 0.812, 0.042, 0.035))
    else:
        m.box(oak, (0, 0.354, d * 0.403), (w * 0.884, 0.422, 0.047))
        m.box(dark, (0, 0.139, 0), (w * 0.90, 0.052, d * 0.88))
    for y, dh in [(0.657, 0.135)] if table else [(0.259, 0.172), (0.467, 0.157)]:
        m.box(dark, (0, y, -d * 0.428), (w * 0.847, dh + 0.021, 0.029))
        rounded(m, oak, (0, y, -d * 0.450), (w * 0.810, dh, 0.031), 0.007)
        pull(m, metal, 0, y + 0.012, -d * 0.488)
    return m


def reading_light(folder):
    m = Model("twin-reading-lamp", folder)
    glaze = m.material("Fired glaze", (0.612, 0.390, 0.239), 0.249, 0.13)
    brass = m.material("Brushed brass", (0.644, 0.482, 0.247), 0.38, 0.61)
    ivory = m.material("Parchment shade", (0.893, 0.829, 0.660), 0.85)
    wire = m.material("Parchment binding", (0.493, 0.414, 0.267), 0.71)
    circle_part(
        m,
        brass,
        (0, 0, 0),
        [(0.002, 0.078, 0.078), (0.014, 0.080, 0.080), (0.020, 0.062, 0.062)],
        28,
    )
    circle_part(
        m,
        glaze,
        (0, 0, 0),
        [
            (0.019, 0.057, 0.057),
            (0.048, 0.067, 0.067),
            (0.085, 0.078, 0.078),
            (0.122, 0.073, 0.073),
            (0.161, 0.044, 0.044),
            (0.195, 0.025, 0.025),
        ],
        36,
    )
    circle_part(
        m,
        brass,
        (0, 0, 0),
        [
            (0.192, 0.033, 0.033),
            (0.206, 0.035, 0.035),
            (0.213, 0.021, 0.021),
            (0.301, 0.014, 0.014),
        ],
        24,
    )
    bulb = m.material("Opal bulb", (0.901, 0.826, 0.657), 0.34)
    m.materials[bulb]["emissiveFactor"] = [0.55, 0.39, 0.20]
    m.materials[ivory]["doubleSided"] = True
    circle_part(
        m,
        bulb,
        (0, 0, 0),
        [
            (0.275, 0.020, 0.020),
            (0.300, 0.037, 0.037),
            (0.319, 0.042, 0.042),
            (0.338, 0.034, 0.034),
            (0.355, 0.008, 0.008),
        ],
        24,
    )
    for sign in [-1.0, 1.0]:
        points = [
            (sign * 0.018, 0.249, 0.0),
            (sign * 0.067, 0.311, 0.0),
            (sign * 0.055, 0.405, 0.0),
            (0.0, 0.435, 0.0),
        ]
        for a, b in pairwise(points):
            rod(m, brass, a, b, 0.003, 0.003, 7)
    # Pleats change the silhouette, catching warm light on alternating facets.
    for i in range(64):

        def polar(n, r, h):
            a = 2 * pi * n / 64
            radius = r * (1 if n % 2 == 0 else 0.95)
            return radius * sin(a), h, radius * cos(a)

        m.quad(
            ivory,
            [
                polar(i, 0.146, 0.254),
                polar(i + 1, 0.146, 0.254),
                polar(i + 1, 0.090, 0.430),
                polar(i, 0.090, 0.430),
            ],
        )
        for r, h in [(0.147, 0.254), (0.092, 0.425)]:
            m.quad(
                wire,
                [
                    polar(i, r, h),
                    polar(i + 1, r, h),
                    polar(i + 1, r, h + 0.006),
                    polar(i, r, h + 0.006),
                ],
            )
    circle_part(
        m,
        brass,
        (0, 0, 0),
        [(0.434, 0.020, 0.020), (0.443, 0.017, 0.017), (0.452, 0.007, 0.007)],
        20,
    )
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        fabrics(folder)
        left = turn_down_other_side(bedding(folder, True))
        left.name = "twin-used-left"
        for model in [
            frame(folder),
            bedding(folder),
            bedding(folder, True),
            left,
            bedside(folder, False),
            bedside(folder, True),
            reading_light(folder),
        ]:
            model.write(out, configure_scene=variant)


if __name__ == "__main__":
    main()
