"""Build two original, double-sided pedestrian crossing markers at metre scale.

The sole is centered at grade, -Z is the primary pedestrian approach, and
the enamel faces incline upward for use from curbside and the game camera.
"""

from argparse import ArgumentParser
import json
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_grocer164_fixtures import round_corners
from build_transit177 import inspect
from build_workshop157_bench import enamel, finish, mapped


FACE_BOTTOM = 1.058
FACE_TOP = 1.460
PANEL_CENTER_Y = 1.259
PANEL_SIZE = (.336, .340)
VARIANTS = {
    "prairie": ((232, 216, 174), (34, 64, 54), (152, 79, 42)),
    "deco": ((48, 48, 48), (246, 227, 166), (186, 150, 93)),
}


def cast_grain(x, y):
    dapple = .28 * sin(.108 * x + .41 * cos(.167 * y))
    pores = .20 * sin(1.23 * x + .69 * y) * cos(.61 * x - 1.19 * y)
    return dapple + pores


def graphic(folder, school):
    """Bake the same recognizable crossing pictogram into both finishes."""
    base, ink, accent = VARIANTS[school]
    width, height = 768, 768
    art = Image.new("RGB", (width, height), base)
    draw = ImageDraw.Draw(art)

    def point(xy):
        return tuple(round(n * size) for n, size in zip(xy, art.size, strict=True))

    def stroke(points, thickness, color=ink):
        pixels = [point(p) for p in points]
        width = round(thickness * art.width)
        draw.line(pixels, fill=color, width=width, joint="curve")
        radius = width / 2
        for x, y in pixels:
            draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=color)

    def shape(points, color):
        draw.polygon([point(p) for p in points], fill=color)

    if school == "prairie":
        draw.rectangle((14, 14, 753, 753), outline=ink, width=8)
        draw.line((39, 89, 728, 89), fill=accent, width=12)
    else:
        shape(((.036, .13), (.115, .045), (.885, .045), (.964, .13),
               (.964, .86), (.88, .954), (.12, .954), (.036, .86)), accent)
        shape(((.055, .141), (.125, .061), (.875, .061), (.945, .141),
               (.945, .852), (.87, .936), (.13, .936), (.055, .852)), base)

    # Arms and legs have rounded joints, and the forward foot stays clear of
    # both the other foot and the crosswalk bars after texture mipmapping.
    stroke(((.525, .565), (.664, .648), (.761, .782)), .083)
    stroke(((.495, .557), (.437, .68), (.282, .77)), .084)
    stroke(((.52, .348), (.368, .42), (.30, .522)), .069)
    stroke(((.565, .36), (.669, .461), (.773, .425)), .069)
    shape(((.52, .305), (.609, .345), (.569, .47), (.557, .591),
           (.435, .578), (.457, .456), (.489, .346)), ink)
    draw.ellipse((*point((.526, .164)), *point((.668, .305))), fill=ink)
    for x in (.246, .451, .656):
        shape(((x, .858), (x + .138, .858), (x + .158, .904), (x - .02, .904)), accent)

    art = art.resize((256, 256), Image.Resampling.LANCZOS)
    rng = Random(189153)
    pixels = []
    for pixel in art.getdata():
        n = rng.choice((-2, -1, 0, 0, 0, 1, 2))
        pixels.append(tuple(min(255, max(0, c + n)) for c in pixel))
    art.putdata(pixels)
    art.save(folder / f"{school}-crossing.png")


def face_half_depth(y):
    """The top of each face is closer to the center and catches the camera."""
    return .101 - (y - FACE_BOTTOM) * .173


def section(model, material, width, bottom, top):
    """Close a sloped head section on both faces."""
    x = width / 2
    low = face_half_depth(bottom)
    high = face_half_depth(top)
    a, b, c, d = (-x, bottom, low), (x, bottom, low), (x, top, high), (-x, top, high)
    e, f, g, h = (x, bottom, -low), (-x, bottom, -low), (-x, top, -high), (x, top, -high)
    for face in ((a, b, c, d), (e, f, g, h), (b, e, h, c), (f, a, d, g),
                 (d, c, h, g), (f, e, b, a)):
        model.quad(material, face)


def plate(model, material, side, width, bottom, top, offset):
    half = side * width / 2
    low = side * (face_half_depth(bottom) + offset)
    high = side * (face_half_depth(top) + offset)
    model.quad(material, [(-half, bottom, low), (half, bottom, low),
                          (half, top, high), (-half, top, high)])


def keeper(model, material, side, x, y, width, height, thickness, offset):
    z = side * (face_half_depth(y) + offset)
    model.box(material, (x, y, z), (width, height, thickness))


def footing(model, school, shell, trim):
    stone = model.material("Light honed limestone curb shoe", (.39, .36, .30), .82)
    if school == "prairie":
        joint = model.material("Recessed bedding seam", (.11, .095, .073), .88)
        round_corners(model, stone, (0, .027, 0), (.418, .054, .296), .036)
        round_corners(model, joint, (0, .055, 0), (.334, .012, .238), .032)
        round_corners(model, shell, (0, .088, 0), (.322, .058, .223), .027)
        round_corners(model, trim, (0, .118, 0), (.238, .015, .168), .018)
        round_corners(model, shell, (0, .614, 0), (.116, .988, .090), .013)
        for x in (-.038, .038):
            for side in (-1, 1):
                model.box(shell, (x, .593, side * .044), (.014, .879, .013))
    else:
        round_corners(model, stone, (0, .021, 0), (.426, .042, .324), .053)
        round_corners(model, shell, (0, .068, 0), (.353, .058, .270), .042)
        round_corners(model, trim, (0, .105, 0), (.271, .020, .190), .034)
        round_corners(model, shell, (0, .151, 0), (.184, .078, .128), .019)
        round_corners(model, shell, (0, .625, 0), (.106, .913, .085), .012)
        for x in (-.030, 0, .030):
            for side in (-1, 1):
                model.box(trim, (x, .635, side * .046), (.008, .820, .013))
    fastener = model.material("Weathered slotted cap", (.23, .20, .15), .47, .54)
    for x in (-.107, .107):
        for z in (-.070, .070):
            model.box(fastener, (x, .120 if school == "prairie" else .116, z),
                      (.023, .013, .021))


def marker(folder, school):
    model = Model(f"civic189-crossing-{school}", folder)
    shell = mapped(model, "Baked powder enamel" if school == "prairie" else "Cast bronze",
                   school, metallic=1.0)
    if school == "prairie":
        trim = model.material("Muted ochre mount band", (.34, .20, .083), .52, .36)
        section(model, shell, .376, 1.045, 1.423)
        section(model, shell, .376, 1.436, FACE_TOP)
        section(model, trim, .394, 1.423, 1.436)
        section(model, shell, .411, FACE_TOP, 1.481)
    else:
        trim = model.material("Tarnished bronze ribs and dress collars", (.26, .17, .086), .43, .64)
        section(model, shell, .369, 1.042, 1.055)
        section(model, shell, .369, 1.082, FACE_TOP)
        section(model, trim, .389, 1.055, 1.082)
        section(model, shell, .367, FACE_TOP, 1.480)
        section(model, trim, .303, 1.480, 1.499)
        section(model, shell, .238, 1.499, 1.516)
    footing(model, school, shell, trim)

    inset = model.material("Raised vitreous enamel panel", (1, 1, 1), .49,
                           base=f"{school}-crossing.png")
    recess = model.material("Inset panel gasket", (.060, .049, .032), .74)
    w, h = PANEL_SIZE
    for side in (-1, 1):
        plate(model, recess, side, w + .017, PANEL_CENTER_Y - h / 2 - .009,
              PANEL_CENTER_Y + h / 2 + .009, .003)
        plate(model, inset, side, w, PANEL_CENTER_Y - h / 2, PANEL_CENTER_Y + h / 2, .004)
        for x in (-.168, .168):
            for y in (1.097, 1.418):
                keeper(model, trim, side, x, y, .010, .012, .010, .006)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="civic189-") as temporary:
        folder = Path(temporary)
        finish(folder, "prairie", (52, 92, 76), enamel, .095, 131, 0, 18901)
        finish(folder, "deco", (96, 79, 65), cast_grain, .20, 151, 171, 18902)
        audit = {}
        for school in VARIANTS:
            graphic(folder, school)
            model = marker(folder, school)
            model.write(args.output)
            path = args.output / f"{model.name}.glb"
            stats = inspect(path, (.22, 1.60, .17))
            assert 1.30 <= stats["bounds_max_m"][1] <= 1.60, (path, stats)
            audit[path.name] = stats
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
