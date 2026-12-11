"""Build original living-room groups for the measured left-rear cabinet mount.

Local +Z is the presentation front and Y=0 is the cabinet's top. The scene
index is school * 6 + kind * 2 + tone, where kinds are Reading, Catchall and
Stoneware and schools are Arts and Crafts, Art Deco and Bauhaus.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin, sqrt
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import ImageDraw

from build_bedroom136_accents import SCHOOLS, TexturedCatalog
from build_court_props import ROOT
from build_focal_furniture import slab
from build_gallery_fittings import rod
from build_living128_decor import book, bowl, leaf_print, substrate
from build_parlor_seating import circle_part


KINDS = ("Reading", "Catchall", "Stoneware")
COLOURS = (
    (
        ("Celadon and honey", (.33, .52, .42), (.67, .48, .29), (.72, .46, .24), (.32, .20, .11)),
        ("Madder and smoked oak", (.66, .31, .24), (.35, .43, .48), (.47, .34, .24), (.26, .18, .13)),
    ),
    (
        ("Petrol and pale brass", (.19, .37, .41), (.74, .61, .40), (.37, .29, .22), (.46, .31, .14)),
        ("Tobacco and rose", (.49, .23, .26), (.80, .52, .46), (.42, .29, .21), (.54, .36, .24)),
    ),
    (
        ("Chalk and vermilion", (.79, .82, .77), (.79, .22, .15), (.71, .73, .71), (.23, .29, .29)),
        ("Slate and mustard", (.32, .42, .42), (.79, .54, .21), (.30, .35, .34), (.22, .25, .22)),
    ),
)


def finish_maps(folder):
    neutral = [
        ("clay", (211, 195, 171), lambda x, y: 3 * cos(x * .67) + 3 * sin(y * 1.53), 247),
        ("oak", (222, 190, 145),
         lambda x, y: 9 * sin(x * .59 + 1.8 * cos(y * .061 + .036 * x)), 173),
        ("cloth", (215, 212, 196), lambda x, y: 6 * cos(x * 2.4) + 7 * cos(y * 1.8), 347),
    ]
    for name, base, grain, seed in neutral:
        substrate((224, 224), base, seed, grain).save(
            folder / f"{name}.jpg", quality=94, subsampling=0
        )
    for school in range(3):
        for tone in range(2):
            cover_map(folder, school, tone)


def cover_map(folder, school, tone):
    grounds = [[(64, 101, 80), (136, 72, 59)],
               [(35, 77, 84), (113, 61, 72)],
               [(165, 62, 46), (208, 159, 63)]]
    image = substrate((240, 192), grounds[school][tone], 177 + school * 207 + tone,
                      lambda x, y: 3 * sin(y * 2.21) + 3 * cos(x * 1.76))
    draw = ImageDraw.Draw(image)
    pale = (221, 205, 153) if school < 2 else (232, 225, 199)
    ink = (42, 65, 60) if school == 0 else (43, 47, 51)
    if school == 0:
        draw.rectangle((16, 13, 224, 178), outline=pale, width=3)
        draw.line(((60, 143), (113, 107), (170, 44)), fill=pale, width=3)
        for start, end in (((104, 113), (62, 77)), ((122, 100), (155, 123)),
                           ((140, 79), (116, 48)), ((156, 61), (196, 76))):
            leaf_print(draw, start, end, 9, pale, ink)
    elif school == 1:
        draw.rectangle((18, 14, 222, 178), outline=pale, width=3)
        for i in range(5):
            x, y = 48 + 16 * i, 114 - 14 * i
            draw.line([(x, 145), (x, y), (x + 52, y), (x + 52, y - 18)],
                      fill=pale if i % 2 == 0 else (173, 136, 95), width=5)
        draw.ellipse((162, 33, 197, 68), fill=pale)
    else:
        draw.rectangle((31, 30, 206, 154), fill=pale)
        draw.ellipse((60, 44, 151, 135), fill=ink)
        draw.rectangle((109, 66, 190, 103), fill=(169, 53, 43) if tone else (199, 149, 53))
        draw.line(((31, 161), (206, 161)), fill=ink, width=5)
    image.save(folder / f"cover-{school}-{tone}.jpg", quality=96, subsampling=0)


def materials(model, school, tone):
    name, glaze, accent, body, edge = COLOURS[school][tone]
    prefix = f"{SCHOOLS[school]} {name}"
    return {
        "glaze": model.material(f"{prefix} glazed stoneware", glaze, .48, base="clay.jpg"),
        "rim": model.material(f"{prefix} contrasting slip", accent, .55, base="clay.jpg"),
        "body": model.material(f"{prefix} tray finish", body, .52,
                               base="oak.jpg" if school < 2 else None),
        "edge": model.material(f"{prefix} fine rim", edge, .53, .48 if school != 0 else .05),
        "cloth": model.material(f"{prefix} cloth volume", accent, .92, base="cloth.jpg"),
        "cover": model.material(f"{prefix} original cover motif", (1, 1, 1), .80,
                                base=f"cover-{school}-{tone}.jpg"),
        "paper": model.material("Deckled cream paper", (.91, .82, .65), .94),
        "fold": model.material(f"{prefix} fold and graphite", (.42, .36, .28), .84),
    }


def tea_cup(model, p, x, z, radius, height, sides, handle):
    circle_part(model, p["rim"], (x, 0, z), [
        (0, radius * 1.30, radius * 1.19), (.005, radius * 1.34, radius * 1.23),
        (.008, radius * 1.27, radius * 1.18),
    ], sides)
    grip_height = .008 + height * .63
    body = [(0, radius * .66, radius * .66), (height * .16, radius * .74, radius * .74),
            (height, radius, radius), (height, radius - .0032, radius - .0032),
            (height * .27, radius * .58, radius * .58)]
    circle_part(model, p["glaze"], (x, .008, z), body, sides)
    if handle:
        loop = [(x + radius * .79, grip_height - .011, z),
                (x + radius + .009, grip_height - .010, z),
                (x + radius + .014, grip_height + .003, z),
                (x + radius + .007, grip_height + .014, z),
                (x + radius * .90, grip_height + .012, z)]
        for a, b in pairwise(loop):
            rod(model, p["glaze"], a, b, .0033, .0033, 8)


def patterned_book(model, p, x, y, z, width, height, depth, school):
    cover = p["cloth"] if school == 0 else p["body"]
    book(model, cover, p["paper"], x, y, z, width, height, depth)
    x0, x1 = x - width * .46, x + width * .46
    z0, z1 = z - depth * .45, z + depth * .43
    display = y + height + .0007
    model.quad(p["cover"], [(x0, display, z1), (x1, display, z1),
                            (x1, display, z0), (x0, display, z0)])


def reading(model, p, school):
    # The companion cup's empty silhouette stays clear of both books.
    bottom = [(-.041, .008, .163, .025, .115), (-.046, -.013, .157, .022, .128),
              (-.041, -.018, .156, .018, .114)][school]
    x, z, w, h, d = bottom
    book(model, p["body"], p["paper"], x, 0, z, w, h, d)
    shift_x, shift_z = [(-.007, -.006), (.004, .018), (-.013, .024)][school]
    patterned_book(model, p, x + shift_x, h, z + shift_z,
                   w - .028, .019 if school < 2 else .012, d - .015, school)
    tea_cup(model, p, [.083, .080, .084][school], [.023, .028, -.008][school],
            [.026, .028, .025][school], [.047, .058, .039][school], [20, 8, 16][school],
            school != 1)


def lip(model, mat, a, b, base, top, inset=0.0):
    ax, az = a
    bx, bz = b
    model.quad(mat, [(ax, base, az), (ax * (1 - inset), top, az * (1 - inset)),
                     (bx * (1 - inset), top, bz * (1 - inset)), (bx, base, bz)])


def tray(model, p, school):
    if school == 1:
        circle_part(model, p["edge"], (0, 0, 0), [
            (0, .109, .071), (.007, .117, .078), (.014, .123, .082),
            (.026, .122, .080), (.026, .114, .073), (.015, .109, .069),
        ], 8)
        slab(model, p["body"], .0152, .171, .098, .013, .003)
        return .0152
    w, d, r = (.231, .154, .031) if school == 0 else (.222, .151, .012)
    slab(model, p["body"], .012, w, d, r, .012)
    # The lip leaves an open interior and physically separates contents from edges.
    side_role = p["body"] if school == 0 else p["glaze"]
    for x in (-w * .471, w * .471):
        model.box(side_role, (x, .018, 0), (.009, .014, d - .057))
    for z in (-d * .450, d * .450):
        top = .021 if school == 0 else .017
        model.box(p["edge"] if school == 0 else p["glaze"], (0, .012 + top * .24, z),
                  (w - .041, top * .50, .008))
    if school == 2:
        lip(model, p["glaze"], (-.104, -.066), (-.104, .066), .012, .026, .06)
    return .012


def envelope(model, p, x, y, z, width, depth):
    model.box(p["paper"], (x, y + .0024, z), (width, .0048, depth))
    turn = z + depth * .263
    fold = y + .0052
    flap = [(x - width * .44, fold, z + depth * .43), (x + width * .44, fold, z + depth * .43),
            (x + width * .28, fold, turn), (x - width * .28, fold, turn)]
    model.quad(p["rim"], flap)
    for x0 in (-width * .27, width * .27):
        rod(model, p["fold"], (x + x0, fold, turn), (x, fold, z - depth * .05),
            .00105, .00105, 4)


def keys(model, p, x, y, z):
    loop = [(x + .011 * cos(i * pi / 4), y + .0028, z + .011 * sin(i * pi / 4))
            for i in range(9)]
    for a, b in pairwise(loop):
        rod(model, p["edge"], a, b, .0026, .0026, 6)
    model.box(p["rim"], (x + .008, y + .0040, z - .018), (.016, .008, .021))
    model.box(p["edge"], (x + .008, y + .0035, z - .038), (.0055, .007, .031))
    model.box(p["edge"], (x + .013, y + .0035, z - .046), (.009, .007, .007))


def catchall(model, p, school):
    surface = tray(model, p, school)
    envelope(model, p, -.034 if school == 1 else -.038, surface, -.002,
             .096 if school == 1 else .103, .071)
    if school == 2:
        rod(model, p["rim"], (.040, surface + .0032, -.038),
            (.075, surface + .0032, .042), .0032, .0032, 8)
        rod(model, p["edge"], (.036, surface + .0033, -.045),
            (.040, surface + .0032, -.038), .0013, .0032, 8)
    else:
        keys(model, p, .062 if school == 0 else .053, surface, .035)


def shell_rings(model, material, center, rings, sides):
    # These turned details need an open section so the hollow vessel remains visible.
    def at(ring, i):
        y, rx, rz = ring
        angle = 2 * pi * i / sides
        return center[0] + rx * cos(angle), center[1] + y, center[2] + rz * sin(angle)

    for a, b in pairwise(rings):
        for i in range(sides):
            model.quad(material, [at(a, i), at(b, i), at(b, i + 1), at(a, i + 1)])


def open_vessel(model, p, profile, center, sides, school):
    top, radius, depth = profile[-1]
    interior = [(top, radius - .006, depth - .006),
                (max(.022, top - .060), radius * .73, depth * .73)]
    circle_part(model, p["glaze"], center, profile + interior, sides)
    shell_rings(model, p["rim"], center, [
        (top - .008, radius * 1.003, depth * 1.003),
        (top + .0012, radius * 1.005, depth * 1.005),
        (top + .0012, radius - .0065, depth - .0065),
        (top - .005, radius - .0065, depth - .0065),
    ], sides)
    if school == 1:
        belt, rx, rz = profile[2]
        shell_rings(model, p["edge"], center, [(belt - .003, rx + .001, rz + .001),
                    (belt + .003, rx + .001, rz + .001)], sides)


def stoneware(model, p, school):
    profiles = [
        [(0, .037, .033), (.014, .044, .038), (.040, .055, .048),
         (.080, .057, .050), (.114, .050, .043), (.139, .033, .029), (.160, .028, .027)],
        [(0, .036, .031), (.018, .048, .041), (.047, .054, .046),
         (.115, .052, .044), (.146, .042, .035), (.158, .030, .027), (.182, .032, .028)],
        [(0, .041, .041), (.014, .043, .043), (.070, .044, .044),
         (.128, .044, .044), (.152, .043, .043), (.168, .038, .038)],
    ]
    x, z = -.049, -.017
    open_vessel(model, p, profiles[school], (x, 0, z), [24, 8, 20][school], school)
    if school == 0:
        def on_face(dx, y):
            lower, upper = next((a, b) for a, b in pairwise(profiles[0]) if a[0] <= y <= b[0])
            portion = (y - lower[0]) / (upper[0] - lower[0])
            rx, rz = [a + (b - a) * portion for a, b in zip(lower[1:], upper[1:], strict=True)]
            return x + dx, y, z + rz * sqrt(1 - (dx / rx) ** 2)

        # The raised strokes follow the actual turned wall of the clay.
        for dx in (-.020, .006, .023):
            sprig = [on_face(dx, .048), on_face(dx - .001, .072), on_face(dx - .006, .093)]
            for a, b in pairwise(sprig):
                rod(model, p["rim"], a, b, .0019, .0015, 6)
    elif school == 2:
        model.box(p["rim"], (x, .074, z + .045), (.055, .106, .006))
    bowl(model, p["rim"], p["glaze"], (.080, 0., .038), [.044, .040, .042][school],
         [.027, .033, .023][school])


def build(folder, output):
    model = TexturedCatalog("living137-cabinet-compositions", folder)
    recipes = []
    for school, school_label in enumerate(SCHOOLS):
        for kind, make in enumerate((reading, catchall, stoneware)):
            first, second = (materials(model, school, tone) for tone in range(2))
            make(model, first, school)
            remap = {mid: second[role] for role, mid in first.items()}
            recipes.append((school, school_label, kind, remap))

    def scenes(doc):
        parts = doc["meshes"][0]["primitives"]
        doc["meshes"], doc["nodes"], doc["scenes"] = [], [], []
        for school, school_label, kind, remap in recipes:
            geometry = [p for p in parts if p["material"] in remap]
            for tone in range(2):
                name = f"{school_label} / {KINDS[kind]} / {COLOURS[school][tone][0]}"
                primitives = geometry if tone == 0 else [
                    dict(p, material=remap[p["material"]]) for p in geometry
                ]
                idx = len(doc["meshes"])
                doc["meshes"].append({"name": name, "primitives": primitives})
                doc["nodes"].append({"name": name, "mesh": idx})
                doc["scenes"].append({"name": name, "nodes": [idx]})

    model.write(output, configure_scene=scenes)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="living137-finish-") as directory:
        folder = Path(directory)
        finish_maps(folder)
        build(folder, output)


if __name__ == "__main__":
    main()
