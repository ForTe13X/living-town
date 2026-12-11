"""Build original exam-room wash, prep, compact wash and wall cabinets.

Floor fixtures use a grade-centred origin and face -Z. Common counter height
is Y=.912 m. Adjacent signed modules can each shift .106 m toward the shared
edge, joining their .788 m wide tops. The wall cabinet's origin is centred on
its mounting face, with all geometry in front of Z=0.

Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_exam86_cabinets.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_domestic76_bath import cylinder, drain, tube
from build_focal_furniture import perimeter


TOP = .912
CENTRE_Z = -.014


def texture_inputs(folder):
    rng = Random(198686)
    surfaces = [
        ("enamel", (360, 280), (105, 144, 137)),
        ("door", (324, 264), (176, 193, 171)),
        ("counter", (512, 384), (202, 193, 162)),
        ("steel", (360, 248), (163, 169, 161)),
    ]
    for name, size, base in surfaces:
        image = Image.new("RGB", size)
        pixels = image.load()
        width, height = size
        for y in range(height):
            for x in range(width):
                shade = 4 * sin(x / 76 + sin(y / 37)) + 2 * sin(y / 20 - x / 87)
                shade += rng.randrange(-3, 4)
                if name == "steel":
                    shade += 3 * sin(y * 1.6 + x / 170)
                pixels[x, y] = tuple(round(v + shade) for v in base)
        draw = ImageDraw.Draw(image)
        if name == "counter":
            for _ in range(1600):
                x, y = rng.randrange(width), rng.randrange(height)
                shade = rng.randrange(-28, 15)
                color = tuple(max(0, min(255, value + shade)) for value in pixels[x, y])
                r = rng.choice([0, 0, 1, 1, 2])
                draw.ellipse((x, y, x + r, y + r), fill=color)
        elif name in ("enamel", "door"):
            for _ in range(200):
                x, y = rng.randrange(width), rng.randrange(height)
                if 19 < x < width - 20 and 21 < y < height - 21 and rng.randrange(4):
                    continue
                tick = min(width - 1, x + rng.randrange(1, 8))
                shift = rng.randrange(-15, 18)
                color = tuple(max(0, min(255, value + shift)) for value in pixels[x, y])
                draw.line((x, y, tick, y), fill=color)
        else:
            for _ in range(310):
                x, y = rng.randrange(width), rng.randrange(height)
                color = tuple(min(255, value + 12) for value in pixels[x, y])
                draw.line((x, y, min(width - 1, x + rng.randrange(2, 18)), y), fill=color)
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)


def palette(m):
    return dict(
        teal=m.material("Faded pale teal enamel", (1, 1, 1), .60, .12, base="enamel.jpg"),
        ivory=m.material("Glazed pale inset front", (1, 1, 1), .55, .08, base="door.jpg"),
        work=m.material("Cream sealed fine-grain worktop", (1, 1, 1), .62, base="counter.jpg"),
        steel=m.material("Brushed stainless splash and sink", (1, 1, 1), .42, .52, base="steel.jpg"),
        chrome=m.material("Satin nickel tap and drawer brackets", (.59, .63, .59), .39, .62),
        trim=m.material("Blue green joints and rolled seams", (.177, .252, .229), .74, .19),
        shadow=m.material("Recessed mineral cove and rubber", (.108, .147, .129), .81),
    )


def loop(y, w, d, r, x=0, z=CENTRE_Z):
    return [(x + v, y, z + u) for v, u in perimeter(w, d, r)]


def bridge(m, mat, a, b):
    for i in range(len(a)):
        j = (i + 1) % len(a)
        m.quad(mat, [a[i], b[i], b[j], a[j]])


def horizontal_finish(m, mat, corners):
    vertices = []
    for x, y, z in corners:
        vertices.append(((x, y, z), (0, 1, 0), (1, 0, 0, -1),
                         (x / .788 + .5, (z - CENTRE_Z) / .618 + .5)))
    m.faces[mat].append(vertices)


def top(m, mat, *, closed=True):
    rings = [
        loop(.865, .738, .574, .022),
        loop(.877, .780, .607, .023),
        loop(.898, .788, .618, .024),
        loop(TOP, .788, .609, .018),
    ]
    for a, b in pairwise(rings[:3]):
        bridge(m, mat["trim"], a, b)
    bridge(m, mat["work"], *rings[2:])
    if closed:
        bottom = rings[0]
        for i in range(0, len(bottom), 2):
            m.quad(mat["trim"], [(0, .865, CENTRE_Z), bottom[i],
                                 bottom[i + 1], bottom[(i + 2) % len(bottom)]])
    return rings[-1]


def safe_apron(m, mat):
    m.box(mat["trim"], (0, 1.003, .277), (.788, .187, .036))
    m.box(mat["ivory"], (0, 1.006, .256), (.778, .172, .014))
    m.box(mat["chrome"], (0, 1.094, .259), (.782, .013, .026))
    m.box(mat["steel"], (0, .934, .256), (.771, .038, .023))


def case(m, mat, *, wet=False):
    # Closed lower shell: the front plates remain individually readable.
    m.box(mat["shadow"], (0, .051, .022), (.708, .102, .493))
    m.box(mat["trim"], (0, .112, .017), (.754, .029, .534))
    if wet:
        # Leave the bowl cavity empty below the finished worktop.
        m.box(mat["teal"], (0, .440, -.004), (.748, .638, .555))
        for x in (-.349, .349):
            m.box(mat["teal"], (x, .807, -.004), (.048, .115, .555))
        m.box(mat["teal"], (0, .807, .263), (.697, .115, .018))
    else:
        m.box(mat["teal"], (0, .493, -.004), (.748, .744, .555))
    m.box(mat["trim"], (0, .493, -.283), (.676, .681, .013))
    for x in (-.361, .361):
        m.box(mat["teal"], (x, .493, -.287), (.042, .723, .026))
    for y in (.141, .830):
        m.box(mat["teal"], (0, y, -.286), (.716, .034, .024))
    m.box(mat["chrome"], (0, .121, -.277), (.727, .015, .021))


def drawer_pull(m, mat, x, y, z, width):
    for end in (-1, 1):
        m.box(mat["trim"], (x + end * width * .34, y, z + .004), (.019, .021, .018))
    m.box(mat["chrome"], (x, y, z - .002), (width, .013, .015))


def panel(m, mat, x, y, width, height):
    m.box(mat["teal"], (x, y, -.288), (width, height, .026))
    m.box(mat["ivory"], (x, y, -.304), (width - .047, height - .050, .012))


def prep_counter(folder):
    m = Model("exam86-prep-counter", folder)
    mat = palette(m)
    case(m, mat)
    panel(m, mat, 0, .743, .680, .145)
    drawer_pull(m, mat, 0, .747, -.3135, .244)
    for x in (-.173, .173):
        panel(m, mat, x, .425, .335, .467)
        drawer_pull(m, mat, x * .39, .574, -.3135, .106)
    rim = top(m, mat)
    for i in range(0, len(rim), 2):
        horizontal_finish(m, mat["work"], [
            (0, TOP, CENTRE_Z), rim[(i + 2) % len(rim)], rim[i + 1], rim[i]
        ])
    safe_apron(m, mat)
    return m


def faucet(m, mat, x, z):
    chrome, shadow = mat["chrome"], mat["shadow"]
    cylinder(m, chrome, x, TOP, z, .041, .020)
    tube(m, chrome, x, [
        (TOP + .015, z), (1.041, z), (1.093, z - .024),
        (1.117, z - .066), (1.108, z - .113), (1.077, z - .149),
        (1.043, z - .154),
    ], .018)
    cylinder(m, chrome, x, 1.027, z - .154, .025, .022)
    cylinder(m, shadow, x, 1.026, z - .154, .017, .005)
    for s in (-1, 1):
        x0 = x + .112 * s
        cylinder(m, chrome, x0, TOP, z, .034, .017)
        cylinder(m, chrome, x0, TOP + .017, z, .022, .028)
        m.box(chrome, (x0, TOP + .047, z - .013), (.054, .013, .076))
        color = (.54, .26, .22) if s < 0 else (.266, .394, .474)
        insert = m.material("Painted hot-cold ceramic index", color, .54)
        cylinder(m, insert, x0, TOP + .054, z, .012, .005, sides=8)


def basin(m, mat, edge, compact):
    x, width, depth = (-.129, .430, .414) if compact else (-.020, .558, .438)
    z = -.065
    flange = loop(TOP, width, depth, .077, x, z)
    for i in range(len(edge)):
        j = (i + 1) % len(edge)
        horizontal_finish(m, mat["work"], [edge[i], flange[i], flange[j], edge[j]])
    profiles = [
        flange,
        loop(.910, width - .018, depth - .018, .074, x, z),
        loop(.889, width - .036, depth - .037, .080, x, z),
        loop(.793, width - .103, depth - .110, .063, x, z),
        loop(.773, width - .155, depth - .143, .051, x, z),
    ]
    for a, b in pairwise(profiles):
        bridge(m, mat["steel"], a, b)
    bottom = profiles[-1]
    for i in range(0, len(bottom), 2):
        m.quad(mat["steel"], [(x, .773, z), bottom[(i + 2) % len(bottom)], bottom[i + 1], bottom[i]])
    drain(m, mat["chrome"], mat["shadow"], x, .773, z + .019, .029)
    for tick in (-.039, .039):
        m.box(mat["chrome"], (x + tick, .876, z - depth * .5 + .038), (.031, .009, .013))
    faucet(m, mat, x, .163)


def wash_cabinet(folder, *, compact):
    m = Model("exam86-wash-compact" if compact else "exam86-wash-cabinet", folder)
    mat = palette(m)
    case(m, mat, wet=True)
    panel(m, mat, 0, .757, .676, .125)
    for x in (-.173, .173):
        panel(m, mat, x, .452, .332, .455)
        for y in (.296, .631):
            m.box(mat["chrome"], (x + (-.146 if x < 0 else .146), y, -.304),
                  (.020, .043, .026))
        drawer_pull(m, mat, x * .37, .505, -.3135, .103)
    safe_apron(m, mat)
    basin(m, mat, top(m, mat, closed=False), compact)
    return m


def wall_cabinet(folder):
    m = Model("exam86-wall-cabinet", folder)
    mat = palette(m)
    m.box(mat["trim"], (0, 0, -.011), (.764, .498, .022))
    m.box(mat["teal"], (0, 0, -.099), (.741, .490, .176))
    for y in (-.244, .244):
        m.box(mat["teal"], (0, y, -.095), (.764, .042, .190))
        m.box(mat["chrome"], (0, y, -.179), (.746, .014, .024))
    m.box(mat["trim"], (0, 0, -.185), (.662, .427, .014))
    for x in (-.174, .174):
        m.box(mat["teal"], (x, .002, -.181), (.329, .433, .044))
        m.box(mat["ivory"], (x, .005, -.201), (.263, .348, .014))
        for y in (-.139, .142):
            m.box(mat["chrome"], (x + (-.149 if x < 0 else .149), y, -.194),
                  (.020, .045, .027))
        drawer_pull(m, mat, x * .41, -.125, -.199, .108)
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="exam86-cabinets-") as temporary:
        folder = Path(temporary)
        texture_inputs(folder)
        for fixture in (wash_cabinet(folder, compact=False), wash_cabinet(folder, compact=True),
                        prep_counter(folder), wall_cabinet(folder)):
            fixture.write(args.output)


if __name__ == "__main__":
    main()
