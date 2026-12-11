"""Build the shared Prairie transfer furniture from metre-scale parts.

All four models stand on Y=0 and face the public along local -Z. The
information board reserves BUS and RAIL digit slots at X=-.207 and +.207,
Y=1.592, Z=-.205, with .303 x .184 m clear in each slot. Draw the live
glyphs at Z=-.216. No transit route or timetable is baked into the model.
"""

from argparse import ArgumentParser
from hashlib import sha256
from itertools import pairwise
import json
from math import cos, hypot, pi, sin, tau
from pathlib import Path
from random import Random
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_retail154_sales import stream
from build_transit172 import front_quad
from build_woodworks import axle, turn
from build_workshop157_bench import enamel, finish, grain, mapped


INK = (27, 46, 49)
PAPER = (235, 225, 199)
BRASS = (240, 185, 100)
BOARD_Z = -.205
SLOTS = (-.207, .207)


def letter(draw, text, at, size, fill, anchor="mm"):
    draw.text(at, text, font=ImageFont.load_default(size=size), fill=fill, anchor=anchor)


def print_faces(folder):
    header = Image.new("RGB", (800, 218), INK)
    ink = ImageDraw.Draw(header)
    ink.rectangle((5, 5, 794, 213), outline=(139, 110, 62), width=5)
    ink.rounded_rectangle((26, 33, 168, 182), radius=14, fill=(46, 105, 93))
    for i in (0, 1, 2):
        ink.line((48, 132 - 21*i, 90, 65 - 6*i, 143, 132 - 21*i),
                 fill=BRASS, width=8)
    letter(ink, "PRAIRIE", (473, 73), 82, PAPER)
    letter(ink, "TRANSFER", (473, 154), 70, BRASS)
    header.resize((1024, 256), Image.Resampling.LANCZOS).save(folder / "transfer-header.png")

    context = Image.new("RGB", (800, 624), PAPER)
    ink = ImageDraw.Draw(context)
    ink.rectangle((5, 5, 794, 618), outline=(127, 110, 78), width=5)
    ink.rectangle((6, 6, 795, 107), fill=INK)
    letter(ink, "BUS   /   SUBWAY", (400, 55), 60, PAPER)
    ink.rounded_rectangle((114, 187, 686, 464), radius=20, fill=(220, 220, 193))
    ink.line((154, 292, 281, 292, 354, 350, 415, 350), fill=(40, 109, 86), width=24)
    ink.line((415, 350, 489, 350, 555, 265, 656, 265), fill=(63, 86, 127), width=24)
    for x, y, color in ((154, 292, (40, 109, 86)), (415, 350, INK),
                        (656, 265, (63, 86, 127))):
        ink.ellipse((x - 21, y - 21, x + 21, y + 21), fill=color,
                    outline=PAPER, width=7)
    letter(ink, "BUS", (186, 215), 42, INK)
    letter(ink, "RAIL", (607, 196), 42, INK)
    letter(ink, "TRANSFER", (414, 431), 34, INK)
    ink.line((54, 512, 746, 512), fill=(170, 145, 101), width=3)
    letter(ink, "FOLLOW THE MARKED WALK", (400, 557), 38, INK)
    context.resize((1024, 1024), Image.Resampling.LANCZOS).save(folder / "transfer-guide.png")

    for name in ("BUS", "RAIL"):
        image = Image.new("RGB", (336, 77), (21, 30, 31))
        draw = ImageDraw.Draw(image)
        letter(draw, name, (168, 39), 62, BRASS)
        image.resize((512, 128), Image.Resampling.LANCZOS).save(folder / f"transfer-{name.lower()}.png")


def aggregate(x, y):
    return .21*sin(x*1.91-y*1.32) + .24*cos(x*.71+y*1.52) + .24*sin(x*2.9+y*3.58)


def clay(x, y):
    return .29*cos(.19*x+.59*y)*sin(x*1.83-y*2.5) + .31*enamel(x, y)


def art(folder):
    print_faces(folder)
    finish(folder, "aggregate", (181, 170, 146), aggregate, .11, 191, 0, 177101)
    finish(folder, "transfer-enamel", (55, 85, 82), enamel, .075, 110, 0, 177111)
    finish(folder, "weathered-oak", (151, 111, 72), grain, .19, 159, 0, 177121)
    finish(folder, "transfer-soil", (88, 69, 51), clay, .30, 208, 0, 177131)


def stone(model):
    return mapped(model, "Honed buff aggregate", "aggregate", metallic=0.)


def teal(model):
    return mapped(model, "Slate teal porcelain enamel", "transfer-enamel", metallic=0.)


def bronze(model):
    return model.material("Patinated bronze fasteners and trim", (.35, .22, .105), .53, .64)


def glass_print(model, description, file):
    return model.material(description, (1, 1, 1), .54, base=file)


def information(folder):
    model = Model("transit177-information", folder)
    base, coated, trim = stone(model), teal(model), bronze(model)
    graphite = model.material("Textured graphite lens frame", (.066, .083, .079), .66)
    glass = model.material("Near-black annunciator lens", (.014, .018, .016), .54)
    header = glass_print(model, "Vitrefied transfer brand panel", "transfer-header.png")
    guide = glass_print(model, "Vitrefied bus-to-subway schematic", "transfer-guide.png")
    round_corners(model, base, (0., .047, .019), (.923, .094, .491), .061)
    round_corners(model, trim, (0., .109, .018), (.810, .031, .368), .047)
    for x in (-.357, .357):
        round_corners(model, coated, (x, .972, .021), (.112, 1.742, .186), .021)
    round_corners(model, coated, (0., 1.430, -.051), (.882, 1.328, .252), .025)
    model.box(graphite, (0., .738, -.061), (.881, .035, .259))
    model.box(trim, (0., 2.108, -.060), (.913, .052, .300))
    round_corners(model, coated, (0., 2.139, -.060), (.930, .040, .327), .032)
    front_quad(model, header, -.187, -.393, .393, 1.849, 2.081)
    front_quad(model, guide, -.186, -.370, .370, .858, 1.430)
    front_quad(model, guide, .082, -.370, .370, .858, 1.430, rear=True)
    model.box(graphite, (0., 1.624, -.188), (.844, .356, .029))
    for x, service in zip(SLOTS, ("bus", "rail"), strict=True):
        art = glass_print(model, f"Etched amber {service.upper()} legend", f"transfer-{service}.png")
        model.box(trim, (x, 1.592, -.199), (.337, .209, .009))
        front_quad(model, glass, BOARD_Z, x - .1515, x + .1515, 1.500, 1.684)
        front_quad(model, art, -.206, x - .158, x + .158, 1.704, 1.788)
    for x in (-.406, .406):
        for y in (.819, 1.452, 1.819, 2.065):
            axle(model, trim, (x, y, -.183), 2, .014, .010, 8)
    model.box(trim, (0., .218, -.081), (.607, .037, .015))
    return model


def bench(folder):
    model = Model("transit177-bench", folder)
    base, coated, trim = stone(model), teal(model), bronze(model)
    timber = mapped(model, "Oiled quartered oak seating", "weathered-oak", metallic=0.)
    grey = model.material("Recessed cast-metal channels", (.062, .089, .081), .65, .36)
    for x in (-.639, .639):
        round_corners(model, base, (x, .125, .054), (.258, .250, .535), .047)
        round_corners(model, coated, (x, .270, .041), (.210, .034, .478), .028)
        for z in (-.098, .186):
            model.box(coated, (x, .343, z), (.094, .131, .077))
        rod(model, coated, (x, .352, .221), (x, .861, .299), .033, .026, 10)
        for z in (-.114, .196):
            axle(model, trim, (x, .297, z), 1, .037, .016, 8)
    for z in (-.157, .168):
        model.box(grey, (0., .402, z), (1.669, .039, .073))
    for z in (-.208, -.103, .002, .107, .212):
        round_corners(model, timber, (0., .441, z), (1.870, .066, .092), .027)
        for x in (-.665, .665):
            axle(model, trim, (x, .475, z), 1, .004, .010, 8)
    for y, z in ((.624, .251), (.734, .266), (.844, .282)):
        round_corners(model, timber, (0., y, z), (1.870, .086, .053), .029)
    for x in (-.821, 0., .821):
        rod(model, coated, (x, .460, -.163), (x, .662, -.098), .024, .022, 9)
        rod(model, coated, (x, .662, -.098), (x, .680, .189), .022, .022, 9)
        round_corners(model, timber, (x, .684, .059), (.075, .039, .364), .015)
    return model


def foliage(model):
    leaf = [model.material("Plant blade grade " + str(i), color, .83)
            for i, color in enumerate(((.16, .28, .081), (.24, .38, .095), (.33, .43, .114)))]
    for i in leaf:
        model.materials[i]["doubleSided"] = True
    return leaf


def leaf_quad(model, mat, start, tip, width):
    x, y, z = start
    u, v, w = tip
    length = hypot(u - x, w - z)
    sx, sz = (w-z) * width / length, (x-u) * width / length
    middle = ((x+u)/2, (y+v)/2 + .025, (z+w)/2)
    a, b, c = middle
    model.quad(mat, (start, (a + sx, b, c + sz), tip, (a - sx, b + .009, c - sz)))


def planter(folder):
    model = Model("transit177-planter", folder)
    base, trim, coated = stone(model), bronze(model), teal(model)
    soil = mapped(model, "Mineral soil and compost fines", "transfer-soil", metallic=0.)
    rng = Random(177812)
    greens = foliage(model)
    stem = model.material("Stems in sun", (.22, .35, .081), .84)
    cone = model.material("Dark coneflower seed heads", (.35, .156, .038), .79)
    gold = model.material("Black-eyed Susan rays", (1., .60, .072), .76)
    purple = model.material("Pale purple coneflower rays", (.64, .26, .43), .81)
    for m in (gold, purple):
        model.materials[m]["doubleSided"] = True
    round_corners(model, base, (0., .044, 0.), (.719, .088, .719), .096)
    round_corners(model, base, (0., .174, 0.), (.846, .206, .846), .084)
    round_corners(model, trim, (0., .283, 0.), (.874, .018, .874), .075)
    for side in (-1, 1):
        model.box(base, (side*.388, .331, 0.), (.095, .098, .865))
        model.box(base, (0., .331, side*.388), (.682, .098, .095))
    round_corners(model, soil, (0., .310, 0.), (.680, .032, .680), .046)
    model.box(coated, (0., .201, -.425), (.293, .060, .009))
    model.box(trim, (0., .209, -.432), (.219, .012, .005))
    for x, z in ((-.137, .018), (.139, -.057), (.095, .178)):
        for blade in range(19):
            angle = blade * 2.4 + rng.uniform(-.14, .14)
            radius = rng.uniform(.113, .239)
            dx, dz = radius*cos(angle), radius*sin(angle)
            height = rng.uniform(.234, .412)
            start = (x, .326, z)
            knee = (x+dx*.44, .326+height, z+dz*.44)
            tip = (x+dx, .326+height*.83, z+dz)
            color = greens[blade % 3]
            leaf_quad(model, color, start, knee, .009)
            leaf_quad(model, color, knee, tip, .009)
    flowers = (
        (-.211, -.194, .807, gold), (-.054, -.211, .884, purple),
        (.143, -.190, .808, gold), (.196, .064, .929, purple),
        (-.161, .172, .880, purple), (-.026, .150, .794, gold),
        (.150, .208, .865, gold), (.019, -.045, .838, purple),
    )
    for x, z, height, rays in flowers:
        root = (x*.74, .322, z*.74)
        stalk = (x*.91, height-.174, z*.93)
        flower = (x, height, z)
        rod(model, stem, root, stalk, .009, .006, 6)
        rod(model, stem, stalk, flower, .006, .005, 6)
        for sign in (-1, 1):
            ref = (x + sign*.087, height-.172+sign*.022, z + sign*.038)
            leaf_quad(model, greens[sign + 1], stalk, ref, .027)
        axle(model, cone, (x, height+.009, z), 1, .024, .028, 12)
        for ray in range(9):
            angle = tau*ray/9 + rng.uniform(-.047, .047)
            ux, uz = cos(angle), sin(angle)
            radius = .082 if rays == purple else .069
            down = .030 if rays == purple else .014
            model.quad(rays, ((x+.020*ux, height, z+.020*uz),
                              (x+.048*ux-.018*uz, height-.010, z+.048*uz+.018*ux),
                              (x+radius*ux, height-down, z+radius*uz),
                              (x+.052*ux+.019*uz, height-.012, z+.052*uz-.019*ux)))
    return model


def wheel(model, tire, alloy, ink, x, z):
    radius = .336
    center = (x, radius, z)
    turn(model, tire, center, 2,
         ((-.021, .303), (-.021, .324), (-.013, radius),
          (.013, radius), (.021, .324), (.021, .303)), 24)
    turn(model, alloy, center, 2,
         ((-.016, .276), (-.016, .307), (.016, .307), (.016, .276)), 24)
    axle(model, ink, center, 2, .111, .041, 12)
    for i in range(13):
        angle = i*tau/13
        rod(model, alloy, (x, radius, z+.018*(-1)**i),
            (x+.28*cos(angle), radius+.28*sin(angle), z), .005, .004, 5)


def bicycle_rack(folder):
    model = Model("transit177-bicycle-rack", folder)
    coated, lock = teal(model), bronze(model)
    alloy = model.material("Satin bicycle alloy", (.49, .51, .47), .54, .76)
    rubber = model.material("Graphite bicycle rubber and saddle", (.051, .057, .049), .91)
    cycle = model.material("Deep rust bicycle enamel", (.58, .116, .060), .45, .07)
    amber = model.material("Honey amber reflectors", (.98, .51, .073), .50)
    z = .116
    for x in (-.401, .401):
        round_corners(model, coated, (x, .024, z), (.205, .048, .205), .022)
        for dx in (-.064, .064):
            axle(model, alloy, (x+dx, .054, z), 1, .017, .013, 8)
    shape = ((-.401, .042, z), (-.401, .697, z), (-.382, .762, z),
             (-.323, .797, z), (.323, .797, z), (.382, .762, z),
             (.401, .697, z), (.401, .042, z))
    for start, end in pairwise(shape):
        rod(model, coated, start, end, .030, .030, 12)
    for x in (-.401, .401):
        axle(model, lock, (x, .192, z), 1, .136, .035, 12)

    z = -.105
    rear, front = (-.529, .336, z), (.529, .336, z)
    crank, seat, headset = (-.060, .341, z), (-.204, .783, z), (.333, .721, z)
    for x in (-.529, .529):
        wheel(model, rubber, alloy, coated, x, z)
    for a, b, r in ((rear, seat, .017), (rear, crank, .016), (crank, seat, .023),
                    (crank, headset, .026), (seat, headset, .024),
                    (front, headset, .024), (headset, (.312, .859, z), .021)):
        rod(model, cycle, a, b, r, r*.83, 10)
    rod(model, alloy, seat, (-.238, .902, z), .017, .017)
    round_corners(model, rubber, (-.222, .922, z), (.248, .058, .152), .037)
    rod(model, alloy, (.323, .852, z), (.403, .955, z), .017, .017)
    for side in (-1, 1):
        sweep = ((.403, .955, z), (.438, .968, z+side*.177), (.409, .956, z+side*.252))
        for a, b in pairwise(sweep):
            rod(model, alloy, a, b, .014, .014)
        rod(model, rubber, sweep[-1], (.388, .952, z+side*.313), .025, .025)
        pedal = (-.06 + side*.141, .341 - side*.104, z + side*.129)
        rod(model, alloy, (-.060, .341, z+side*.122), pedal, .017, .017)
        model.box(rubber, pedal, (.077, .028, .099))
    axle(model, alloy, crank, 2, .213, .078, 16)
    for a, b in (((-.52, .362, -.155), (-.06, .417, -.155)),
                 ((-.52, .310, -.155), (-.06, .265, -.155))):
        rod(model, rubber, a, b, .009, .009, 6)
    model.box(amber, (.358, .770, z), (.039, .046, .065))
    model.box(amber, (-.317, .870, z), (.035, .042, .061))
    tether = ((-.320, .722, -.134), (-.279, .747, -.115), (-.347, .706, .129),
              (-.426, .649, .129), (-.417, .636, .071), (-.320, .722, -.134))
    for a, b in pairwise(tether):
        rod(model, lock, a, b, .012, .012, 7)
    model.box(amber, (-.369, .673, .133), (.080, .050, .067))
    return model


def attach_metadata(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie transfer street furniture"
    doc["asset"]["extras"] = {"metersPerUnit": 1, "publicFacing": "-Z"}


def inspect(path, footprint):
    raw = path.read_bytes()
    size = unpack_from("<I", raw, 12)[0]
    doc, payload = json.loads(raw[20:20+size]), raw[28+size:]
    assert all("bufferView" in image for image in doc["images"])
    triangles = 0
    vertices = []
    for primitive in doc["meshes"][0]["primitives"]:
        vertices.extend(stream(doc, payload, primitive["attributes"]["POSITION"], "<3f"))
        triangles += doc["accessors"][primitive["indices"]]["count"] // 3
    axes = tuple(zip(*vertices))
    low, high = [min(a) for a in axes], [max(a) for a in axes]
    assert abs(low[1]) < .00003 and 0 < triangles < 9000, (path.name, low, triangles)
    for axis, limit in enumerate(footprint):
        assert high[axis] <= limit + .00003, (path.name, low, high)
        assert low[axis] >= -limit - .00003, (path.name, low, high)
    assert not path.stem.endswith("information") or 2.0 <= high[1] <= 2.25
    return {"bounds_min_m": [round(n, 6) for n in low],
            "bounds_max_m": [round(n, 6) for n in high], "triangles": triangles,
            "sha256": sha256(raw).hexdigest()}


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    audit = {}
    with TemporaryDirectory(prefix="transit177-") as inputs:
        folder = Path(inputs)
        art(folder)
        for builder, bound in ((information, (.475, 2.25, .450)),
                               (bench, (.970, 1.0, .450)),
                               (planter, (.475, 1.0, .475)),
                               (bicycle_rack, (.970, 1.13, .450))):
            model = builder(folder)
            model.write(args.output, configure_scene=attach_metadata)
            file = args.output / f"{model.name}.glb"
            audit[file.name] = inspect(file, bound)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
