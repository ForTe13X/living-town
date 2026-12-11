"""Build the original Prairie Orchard preserves fixtures with -Z facing the aisle."""

from argparse import ArgumentParser
import json
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_grocer164_fixtures import round_corners
from build_postal185 import label, print_material, verify
from build_retail154_sales import front_card
from build_woodworks import axle
from build_workshop157_bench import enamel, finish, grain, mapped


SALE_X = (-.164, .164)
SALE_Z = -.055
DECKS = (.514, .914, 1.274)
JAR_RADIUS = .072
JAR_HEIGHT = .194
WELL_RADIUS = .077
JAR_POCKETS = tuple((x, y, SALE_Z) for y in (.914, 1.274, .514) for x in SALE_X)
BENCH_TOP = (0., .872, 0., .818, .452, .310)
BENCH_CASES = tuple((x, .226, 0., .422, .330, .30) for x in (-.224, .224))
TRAY_CONTACTS = ((-.099, .020, 0.), (.099, .020, 0.))
TRAY_GRIPS = ((-.196, .061, 0.), (.196, .061, 0.))


def kraft_texture(x, y):
    return .17 * sin(x * .83 + sin(y * .21)) + .29 * cos(y * 1.84) * sin(x * .49)


def brand_mark(draw, x, y, r, tint):
    draw.ellipse((x - r, y - r, x + r, y + r), outline=tint, width=max(2, r // 7))
    draw.ellipse((x - r * .61, y - r * .20, x + r * .51, y + r * .66), fill=tint)
    draw.ellipse((x - r * .27, y - r * .57, x + r * .62, y - r * .23), fill=tint)


def textures(folder):
    for name, base, pattern, relief, roughness, metal, seed in [
        ("white-oak", (168, 132, 91), grain, .15, 176, 0, 19600),
        ("hard-maple", (190, 163, 119), grain, .15, 170, 0, 19601),
        ("spruce", (57, 94, 81), enamel, .095, 152, 12, 19602),
        ("kraft", (168, 125, 72), kraft_texture, .14, 193, 0, 19603),
    ]:
        finish(folder, name, base, pattern, relief, roughness, metal, seed)

    cream = (239, 221, 176)
    burgundy = (104, 55, 45)
    display = Image.new("RGB", (578, 132), burgundy)
    art = ImageDraw.Draw(display)
    art.rounded_rectangle((5, 5, 572, 126), radius=14, outline=(175, 132, 90), width=4)
    brand_mark(art, 61, 67, 34, cream)
    label(art, "PRESERVES", (323, 62), 69, cream)
    display.save(folder / "preserves-display.png")

    jar = Image.new("RGB", (320, 212), cream)
    art = ImageDraw.Draw(jar)
    art.rectangle((0, 0, 319, 26), fill=burgundy)
    art.rectangle((0, 159, 319, 211), fill=burgundy)
    brand_mark(art, 160, 63, 23, burgundy)
    label(art, "PRAIRIE ORCHARD", (160, 112), 26, burgundy)
    label(art, "APPLE PRESERVES", (160, 145), 29, burgundy)
    label(art, "ORCHARD PANTRY", (160, 184), 23, cream)
    jar.save(folder / "preserves-label.png")

    unpack = Image.new("RGB", (360, 96), (48, 69, 57))
    art = ImageDraw.Draw(unpack)
    art.rectangle((3, 3, 356, 92), outline=(118, 144, 112), width=3)
    label(art, "CASE UNPACK", (180, 46), 48, cream)
    unpack.save(folder / "preserves-unpack.png")


def shelf_rail(model, frame, ticket, height):
    width = .814
    left, right = -width * .5, width * .5
    a, b = (left, height - .031, -.234), (right, height - .031, -.234)
    c, d = (right, height + .016, -.206), (left, height + .016, -.206)
    e, f, g, h = [(x, height - .042, z) for x, _, z in (a, b, c, d)]
    for face in ((a, d, c, b), (e, f, g, h), (b, f, e, a),
                 (d, h, g, c), (e, h, d, a), (b, c, g, f)):
        model.quad(frame, face)
    for x in SALE_X:
        model.quad(ticket, [
            (x + .075, height - .025, -.232), (x - .075, height - .025, -.232),
            (x - .075, height + .010, -.211), (x + .075, height + .010, -.211),
        ])


def ring(model, material, x, z, y, profile, segments=24):
    def point(i, height, radius):
        angle = i * 2. * pi / segments
        return x - radius * sin(angle), y + height, z - radius * cos(angle)

    for (low, outer), (high, inner) in zip(profile, profile[1:]):
        for i in range(segments):
            model.quad(material, [
                point(i, low, outer), point(i + 1, low, outer),
                point(i + 1, high, inner), point(i, high, inner),
            ])


def shelf(folder):
    model = Model("preserves196-shelf", folder)
    oak = mapped(model, "Oiled white oak pantry decks", "white-oak", metallic=0.)
    enamel_green = mapped(model, "Deep spruce storage enamel", "spruce", metallic=1.)
    warm_metal = model.material("Brushed bronze ferrules and rail rim", (.34, .246, .128), .49, .49)
    charcoal = model.material("Rubber feet and rack shadows", (.042, .057, .051), .83)
    card = model.material("Warm unpriced stock labels", (.71, .63, .46), .86)
    wells = model.material("Dark brass jar-puck rim", (.28, .19, .096), .54, .31)
    printed = print_material(model, "Painted PRESERVES aisle placard", "preserves-display")
    for x in (-.424, .424):
        round_corners(model, charcoal, (x, .022, .010), (.088, .044, .426), .013)
        round_corners(model, enamel_green, (x, .775, .199), (.060, 1.490, .071), .010)
        round_corners(model, oak, (x, .674, -.149), (.067, 1.288, .083), .012)
        for y in (.10, .350, .736, 1.103):
            model.box(enamel_green, (x, y, .020), (.061, .044, .325))
        for y in (.427, .832, 1.204):
            axle(model, warm_metal, (x, y, -.193), 2, .012, .011, 10)
    model.box(enamel_green, (0., .094, -.180), (.827, .085, .038))
    model.box(oak, (0., .265, .199), (.831, .071, .044))
    for y in DECKS:
        round_corners(model, oak, (0., y - .022, -.005), (.876, .044, .416), .017)
        model.box(enamel_green, (0., y + .032, .189), (.828, .064, .045))
        shelf_rail(model, warm_metal, card, y)
        for x in SALE_X:
            ring(model, wells, x, SALE_Z, y, [
                (0., .088), (.007, .086), (.007, WELL_RADIUS), (0., WELL_RADIUS),
            ])
    round_corners(model, oak, (0., 1.589, .182), (.927, .046, .105), .018)
    model.box(enamel_green, (0., 1.513, .169), (.861, .119, .045))
    model.box(warm_metal, (0., 1.516, .142), (.804, .112, .012))
    front_card(model, printed, 0., 1.517, .135, .785, .103)
    return model


def bench(folder):
    model = Model("preserves196-bench", folder)
    top = mapped(model, "Light sealed maple worktop", "hard-maple", metallic=0.)
    green = mapped(model, "Spruce powder-coated steel", "spruce", metallic=1.)
    hardware = model.material("Satin galvanized corner straps", (.38, .42, .38), .52, .58)
    dark = model.material("Bench rubber foot and lower shelf seams", (.051, .060, .052), .80)
    marking = model.material("Stencilled warm carton stop lines", (.54, .37, .186), .71)
    sign = print_material(model, "Case unpacking station placard", "preserves-unpack")
    for x in (-.415, .415):
        for z in (-.245, .240):
            round_corners(model, dark, (x, .019, z), (.092, .038, .091), .010)
            round_corners(model, green, (x, .424, z), (.064, .784, .064), .010)
        model.box(green, (x, .184, -.003), (.065, .060, .490))
        model.box(hardware, (x, .739, -.283), (.065, .062, .012))
    model.box(green, (0., .765, -.247), (.832, .070, .043))
    model.box(green, (0., .773, .242), (.832, .058, .046))
    model.box(green, (0., .333, .241), (.827, .085, .044))
    round_corners(model, top, (0., .201, 0.), (.894, .050, .463), .018)
    model.box(dark, (0., .254, .205), (.879, .058, .032))
    for x in (-.450, .0, .450):
        model.box(marking, (x, .226, -.196), (.012, .006, .062))
    round_corners(model, top, (0., .839, 0.), (.932, .066, .644), .022)
    model.box(green, (0., .928, .275), (.846, .120, .051))
    model.box(hardware, (0., .993, .276), (.858, .014, .075))
    model.box(hardware, (0., .742, -.273), (.299, .086, .021))
    front_card(model, sign, 0., .743, -.285, .277, .071)
    return model


def jar_materials(model):
    fruit = model.material("Dark red preserves and polished glass", (.234, .045, .025), .29)
    glass = model.material("Thick amber glass at the heel and shoulder", (.171, .078, .045), .26)
    gold = model.material("Pressed brass-colour steel lid", (.68, .48, .162), .38, .47)
    seal = model.material("Dark closure seam", (.101, .065, .027), .48, .13)
    print_band = print_material(model, "Prairie Orchard printed paper band", "preserves-label")
    return fruit, glass, gold, seal, print_band


def product(model, materials, contact):
    fruit, glass, gold, seal, print_band = materials
    x, y, z = contact
    ring(model, glass, x, z, y, [
        (0., .012), (0., .060), (.004, .067), (.011, .071), (.024, .071),
    ])
    axle(model, glass, (x, y + .001, z), 1, .002, .012, 24)
    ring(model, fruit, x, z, y, [(.024, .071), (.139, .071)])
    ring(model, glass, x, z, y, [
        (.139, .071), (.149, .070), (.160, .063), (.170, .057), (.175, .057),
    ])
    ring(model, seal, x, z, y, [(.173, .057), (.175, .064), (.180, .064)])
    ring(model, gold, x, z, y, [
        (.177, .064), (.178, .068), (.184, .069), (.192, .068),
        (.194, .065), (.194, .044), (.192, .043), (.192, .012),
    ])
    axle(model, gold, (x, y + .190, z), 1, .004, .012, 24)
    sectors = 10

    def point(i, height):
        angle = (i - sectors * .5) * pi / 12.
        return x - JAR_RADIUS * sin(angle), y + height, z - JAR_RADIUS * cos(angle)

    for i in range(sectors):
        model.quad(print_band, [
            point(i, .039), point(i + 1, .039), point(i + 1, .128), point(i, .128),
        ], (i / sectors, 0., (i + 1) / sectors, 1.))


def jar(folder):
    model = Model("preserves196-jar", folder)
    product(model, jar_materials(model), (0., 0., 0.))
    return model


def tray(folder):
    model = Model("preserves196-tray", folder)
    board = mapped(model, "Printed kraft carry tray", "kraft", metallic=0.)
    cut = model.material("Exposed paper flute edges", (.57, .35, .14), .88)
    ink = model.material("Prairie Orchard berry ink", (.228, .088, .048), .82)
    print_band = print_material(model, "Prairie Orchard carry tray band", "preserves-display")
    round_corners(model, board, (0., .010, 0.), (.418, .020, .244), .012)
    for z in (-.116, .116):
        model.box(board, (0., .052, z), (.411, .064, .012))
        model.box(cut, (0., .084, z), (.409, .005, .012))
    for x in (-.201, .201):
        model.box(board, (x, .036, 0.), (.011, .032, .217))
        for z in (-.079, .079):
            model.box(board, (x, .065, z), (.011, .061, .065))
        model.box(board, (x, .100, 0.), (.014, .017, .222))
        model.box(cut, (x, .110, 0.), (.013, .005, .222))
    model.box(board, (0., .045, 0.), (.012, .050, .213))
    model.box(ink, (0., .052, -.123), (.246, .046, .003))
    front_card(model, print_band, 0., .052, -.125, .234, .040)
    materials = jar_materials(model)
    for contact in TRAY_CONTACTS:
        product(model, materials, contact)
    return model


def build(out):
    out.mkdir(parents=True, exist_ok=True)
    report = {}
    with TemporaryDirectory(prefix="preserves196-") as temp:
        folder = Path(temp)
        textures(folder)
        wells = tuple((*pocket, .100, .100, .210) for pocket in JAR_POCKETS)
        for builder, limits, supports, contact in [
            (shelf, (.468, 1.612, .235), wells, {
                "pocketsM": JAR_POCKETS, "wellRadiusM": WELL_RADIUS,
            }),
            (bench, (.466, 1.001, .322), (BENCH_TOP, *BENCH_CASES), {
                "worktopM": BENCH_TOP[:3], "caseCentersM": [slot[:3] for slot in BENCH_CASES],
            }),
            (jar, (JAR_RADIUS, JAR_HEIGHT, JAR_RADIUS), (), {"diameterM": JAR_RADIUS * 2.}),
            (tray, (.209, .214, .125), (), {"gripsM": TRAY_GRIPS, "jarCentersM": TRAY_CONTACTS}),
        ]:
            model = builder(folder)

            def extras(doc):
                doc["asset"].update(
                    generator="Survival Lab Prairie Orchard preserves fixtures",
                    extras={"publicFacing": "-Z", "metersPerUnit": 1, **contact},
                )

            model.write(out, configure_scene=extras)
            path = out / f"{model.name}.glb"
            report[path.name] = {**verify(path, limits, supports), **contact}
    return report


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    options = parser.parse_args()
    report = build(options.output)
    if options.audit:
        options.audit.parent.mkdir(parents=True, exist_ok=True)
        options.audit.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
