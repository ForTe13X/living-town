"""Build original metre-scale fixtures for a sheet-fed corrugated converter."""

from argparse import ArgumentParser
import json
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_postal185 import label, verify
from build_retail154_sales import front_card
from build_woodworks import axle
from build_workshop157_bench import enamel, finish, grain, mapped


BELT_HEIGHT = .94
LINE_SHIFT = (0., 0., .5)
STATUS_LIGHT = (1.142, 1.25, -.37)
PALLET_CONTACT = (0., .145, 0.)
PALLET_SUPPORT = (*PALLET_CONTACT, .76, .68, .285)
BENCH_CONTACT = (0., .88, -.035)
BENCH_SUPPORT = (*BENCH_CONTACT, .70, .58, .43)
TRIM_CONTACT = (0., .10, .012)
TRIM_SUPPORT = (*TRIM_CONTACT, .60, .60, .41)


def textures(folder):
    colours = [
        ("teal", (51, 100, 108), enamel, .14, 147, 42),
        ("cream", (176, 175, 151), enamel, .16, 151, 37),
        ("rust", (142, 79, 58), enamel, .15, 147, 46),
        ("coral", (175, 64, 42), enamel, .11, 144, 33),
        ("steel", (138, 146, 146), lambda x, y: .18 * sin(x * .87) + .13 * cos(y * .37), .13, 131, 183),
        ("rubber", (52, 57, 53), lambda x, y: .39 * cos(x * .95) + .26 * sin(y * 1.44), .20, 205, 0),
        ("belt", (78, 101, 80), lambda x, y: .52 * cos(x * 1.63 + y * .21), .21, 186, 0),
        ("birch", (169, 141, 103), grain, .24, 184, 0),
        ("kraft", (179, 146, 104), lambda x, y: .47 * sin(y * .91) * cos(x * .36) + .15 * sin(y * .13),
         .17, 197, 0),
        ("creased", (143, 109, 74), lambda x, y: .46 * sin(x * 1.67) + .25 * cos(y * .63), .22, 196, 0),
    ]
    for seed, (name, color, pattern, strength, roughness, metallic) in enumerate(colours, 19440):
        finish(folder, name, color, pattern, strength, roughness, metallic, seed)

    cards = [
        ("feed", "SHEET FEED", "INFEED BELT", (34, 63, 66)),
        ("flexo", "FLEXO", "TWO COLOR PRINT", (48, 68, 68)),
        ("slot", "SLOT + SCORE", "GUARDED CUTTING HEAD", (93, 58, 46)),
        ("fold", "FOLD + GLUE", "DELIVERY COUNTER", (46, 65, 57)),
        ("trim", "BOARD TRIM", "CLEAN RECOVERY", (49, 72, 69)),
        ("cases", "PRAIRIE CASES", "STRAPPED FLAT LOT", (37, 72, 75)),
        ("preserves", "PRAIRIE ORCHARD", "PRESERVES", (77, 48, 40)),
        ("pack", "CASE PACK", "PRESERVES DISPATCH", (49, 69, 67)),
    ]
    for name, title, subtitle, background in cards:
        image = Image.new("RGB", (512, 128), background)
        draw = ImageDraw.Draw(image)
        draw.rounded_rectangle((5, 6, 506, 121), 8, outline=(215, 175, 89), width=3)
        label(draw, title, (256, 48), 46, (243, 232, 200))
        label(draw, subtitle, (256, 95), 24, (243, 232, 200))
        image.save(folder / f"{name}.png")


def coat(model, label_text, name):
    return mapped(model, label_text, name, metallic=1. if name in {"teal", "cream", "rust", "coral", "steel"} else 0.)


def card(model, name, roughness=.64):
    return model.material(name, (1., 1., 1.), roughness, base=f"{name}.png")


def side_card(model, material, x, y, z, width, height):
    lo, hi = y - height * .5, y + height * .5
    near, far = z - width * .5, z + width * .5
    model.quad(material, ((x, lo, far), (x, lo, near), (x, hi, near), (x, hi, far)))


def top_card(model, material, x, y, z, width, depth):
    left, right = x - width * .5, x + width * .5
    near, far = z - depth * .5, z + depth * .5
    model.quad(material, ((right, y, near), (left, y, near), (left, y, far), (right, y, far)))


def frame(model, paint, steel):
    for z in (-2.61, -1.54, -.66, .48, 1.46, 2.60):
        for x in (-.772, .772):
            model.box(steel, (x, .023, z), (.173, .046, .166))
            model.box(paint, (x, .433, z), (.105, .788, .098))
        model.box(paint, (0., .269, z), (1.64, .084, .070))
    for x in (-.759, .759):
        model.box(paint, (x, .795, 0.), (.141, .210, 5.62))
        model.box(steel, (x, .915, 0.), (.151, .035, 5.63))


def sheet_feed(model, body, steel, rubber, belt):
    for x in (-.569, .569):
        model.box(body, (x, 1.020, -2.155), (.121, .16, 1.37))
        for z in (-2.60, -1.70):
            model.box(steel, (x, 1.136, z), (.077, .141, .096))
    for x in (-.364, 0., .364):
        model.box(belt, (x, BELT_HEIGHT - .022, -2.16), (.221, .044, 1.185))
        for z in (-2.68, -1.63):
            axle(model, rubber, (x, .892, z), 0, .223, .052, 12)
    for z in (-2.785, -2.758, -1.526):
        axle(model, steel, (0., .904, z), 0, 1.02, .030, 12)
    model.box(body, (0., 1.256, -1.53), (1.33, .112, .196))
    front_card(model, card(model, "feed"), 0., 1.256, -1.631, .647, .093)


def guarded_heads(model, paint, trim_paint, steel, rubber, belt):
    model.box(belt, (0., BELT_HEIGHT - .038, -.433), (.931, .076, 2.04))
    glaze = model.material("Deep green inspection recess", (.13, .205, .18), .48, .20)
    amber = model.material("Wheel hub paint", (.68, .54, .25), .63)
    for stage, z, colour, top in [("flexo", -1.074, paint, 1.757),
                                   ("flexo", -.516, paint, 1.72), ("slot", .082, trim_paint, 1.686)]:
        guard = -.065 if stage == "slot" else .0
        for x in (-.76, .76):
            model.box(colour, (x, 1.235, z), (.198, .664, .482))
            cap_sign = 1. if x > 0. else -1.
            model.box(glaze, (x + cap_sign * .103, 1.372, z), (.019, .203, .323))
            for dz in (-.101, 0., .101):
                model.box(steel, (x + cap_sign * .114, 1.372, z + dz), (.022, .213, .018))
        model.box(colour, (0., top - .089, z), (1.718, .178, .486))
        model.box(steel, (0., top + .005, z - .027), (1.501, .013, .392))
        axle(model, rubber, (0., 1.054 + guard, z - .092), 0, 1.306, .116, 14)
        axle(model, steel, (0., 1.217 + guard, z + .073), 0, 1.254, .087, 14)
        if stage == "slot":
            for x in (-.452, -.208, .194, .450):
                axle(model, amber, (x, 1.217 + guard, z + .073), 0, .026, .128, 14)
    side_card(model, card(model, "flexo"), .870, 1.655, -1.074, .418, .105)
    side_card(model, card(model, "slot"), .870, 1.585, .082, .418, .105)
    model.box(trim_paint, (-.976, 1.176, -.516), (.276, .393, .406))
    model.box(paint, (-.938, .914, -.516), (.161, .156, .076))
    for z in (-.640, -.577, -.514, -.451, -.388):
        model.box(rubber, (-1.116, 1.179, z), (.014, .244, .021))


def folder_counter(model, paint, guard, steel, rubber, belt):
    for x in (-.568, .568):
        model.box(paint, (x, .986, 1.603), (.128, .285, 2.27))
        for z in (.780, 1.53, 2.15):
            model.box(guard, (x, 1.249, z), (.059, .281, .074))
        rod(model, guard, (x, 1.383, .780), (x, 1.383, 2.15), .022, .022, 8)
    model.box(belt, (0., BELT_HEIGHT - .029, 1.677), (.986, .058, 2.203))
    for x in (-1., 1.):
        rod(model, steel, (x * .560, 1.120, .650), (x * .242, 1.190, 1.732), .032, .029, 8)
        rod(model, rubber, (x * .513, 1.055, .685), (x * .239, 1.053, 1.997), .047, .047, 8)
        axle(model, steel, (x * .250, 1.058, 1.871), 0, .189, .088, 14)
    model.box(paint, (0., 1.358, 2.196), (1.21, .208, .313))
    model.box(guard, (0., 1.188, 2.196), (1.20, .083, .195))
    side_card(model, card(model, "fold"), .609, 1.358, 2.196, .296, .109)
    for az in (2.369, 2.506, 2.634, 2.781):
        axle(model, steel, (0., .904, az), 0, 1.062, .035, 12)
    model.box(guard, (0., .887, 2.823), (1.14, .101, .054))


def panel_controls(model, paint, steel, rubber):
    salmon = model.material("Mushroom stop control", (.72, .077, .047), .39)
    green = model.material("Run jewel lens", (.38, .62, .27), .34)
    screen = model.material("Muted dark green operator display", (.143, .330, .282), .49)
    model.box(paint, (.974, .923, -.364), (.113, .480, .119))
    model.box(paint, (.994, 1.258, -.374), (.248, .372, .614))
    model.box(rubber, (1.121, 1.372, -.399), (.013, .108, .339))
    model.box(screen, (1.129, 1.372, -.399), (.009, .078, .295))
    for z in (-.522, -.477, -.436):
        model.box(steel, (1.134, 1.364, z), (.004, .020, .013))
    axle(model, salmon, (1.130, 1.25, -.568), 0, .031, .047, 14)
    axle(model, green, (1.131, 1.25, -.37), 0, .020, .029, 14)
    for z in (-.264, -.198):
        axle(model, steel, (1.129, 1.25, z), 0, .018, .021, 12)


def line(folder):
    model = Model("corrugated194-line", folder)
    teal = coat(model, "Worn blue-green frame enamel", "teal")
    cream = coat(model, "Cream powder-coated printing guards", "cream")
    rust = coat(model, "Oxide red slotter hoods", "rust")
    coral = coat(model, "High visibility folding rails", "coral")
    steel = coat(model, "Machined and brushed steel rollers", "steel")
    rubber = coat(model, "Carbon black nip and switch housings", "rubber")
    belt = coat(model, "Green woven conveyor belting", "belt")
    frame(model, teal, steel)
    sheet_feed(model, teal, steel, rubber, belt)
    guarded_heads(model, cream, rust, steel, rubber, belt)
    folder_counter(model, teal, coral, steel, rubber, belt)
    panel_controls(model, teal, steel, rubber)
    return model


def blank(model, kraft, medium, x, bottom, z, width, depth, thick):
    """Two outer liners and a visible exposed flute section across the cut."""
    liner = .0018
    for y in (bottom + liner / 2, bottom + thick - liner / 2):
        model.box(kraft, (x, y, z), (width, liner, depth))
    for side in (-1., 1.):
        model.box(medium, (x + side * (width * .5 - .0009), bottom + thick * .5, z),
                  (.0018, thick - 2. * liner, depth))
    count = round(width / .0079) * 4
    for zz, sign in [(z - depth * .5, -1.), (z + depth * .5, 1.)]:
        def edge(i):
            t = i / count
            ordinate = (.5 - .44 * cos(t * count * pi / 2)) * (thick - liner * 2)
            return (x - width * .5 + width * t, bottom + liner + ordinate, zz)

        for i in range(count):
            a, b = edge(i), edge(i + 1)
            front = ((a[0], a[1] - .0007, zz), (b[0], b[1] - .0007, zz),
                     (b[0], b[1] + .0007, zz), (a[0], a[1] + .0007, zz))
            model.quad(medium, tuple(reversed(front)) if sign < 0. else front)


def sheet_stack(folder, finished):
    model = Model("corrugated194-flat-cases" if finished else "corrugated194-raw-sheets", folder)
    kraft = coat(model, "Speckled corrugated liner", "kraft")
    medium = coat(model, "Exposed fluted medium", "creased")
    ink = model.material("Body fold score", (.34, .22, .12), .83)
    strap = coat(model, "Deep green shipping straps", "belt")
    # Alternate liner and profile bands carry the stack's many close layers into the mip distance.
    levels = 12 if finished else 17
    thick = .013 if finished else .009
    width = .664 if finished else .684
    depth = .612 if finished else .634
    rng = Random(194901 if finished else 194902)
    model.box(kraft, (0., .00075, 0.), (width, .0015, depth))
    for row in range(levels - 1):
        bottom = row * thick
        x, z = (rng.uniform(-.008, .008), rng.uniform(-.008, .008))
        model.box(medium, (x, bottom + thick * .5, z), (width, thick - .001, depth))
        model.box(kraft, (x, bottom + thick - .002, z), (width + .003, .002, depth + .003))
    blank(model, kraft, medium, 0., (levels - 1) * thick, 0., width, depth, thick)
    if finished:
        top = levels * thick
        for edge in (-.209, -.085, .084, .215):
            model.box(ink, (edge, top + .0004, 0.), (.008, .001, .576))
        for x in (-.250, .250):
            model.box(strap, (x, top + .004, 0.), (.022, .008, depth + .020))
            for z in (-.5 * depth - .010, .5 * depth + .010):
                model.box(strap, (x, top * .5, z), (.024, top, .008))
        top_card(model, card(model, "cases", .78), 0., top + .0012, -.063, .302, .095)
    return model


def raw_sheets(folder):
    return sheet_stack(folder, False)


def flat_cases(folder):
    return sheet_stack(folder, True)


def trim_bin(folder):
    model = Model("corrugated194-trim-bin", folder)
    paint = coat(model, "Green board recovery paint", "teal")
    steel = coat(model, "Bent sheet and reinforcing corners", "steel")
    model.box(steel, (0., .05, 0.), (.822, .10, .80))
    for x in (-.388, .388):
        model.box(paint, (x, .378, 0.), (.055, .556, .801))
        model.box(steel, (x, .657, 0.), (.078, .035, .813))
        for z in (-.354, .347):
            model.box(steel, (x, .356, z), (.075, .661, .067))
    model.box(paint, (0., .386, .387), (.827, .574, .052))
    model.box(paint, (0., .28, -.387), (.824, .362, .052))
    model.box(steel, (0., .461, -.386), (.833, .036, .064))
    front_card(model, card(model, "trim"), 0., .327, -.417, .63, .152)
    for x in (-.245, .245):
        rod(model, steel, (x - .05, .223, -.428), (x + .05, .223, -.428), .011, .011, 8)
    return model


def trim_fill(folder):
    model = Model("corrugated194-trim-fill", folder)
    kraft = coat(model, "Recoverable kraft slitter waste", "kraft")
    dark = coat(model, "Dark shredded fluting and folds", "creased")
    rng = Random(194960)
    model.box(dark, (0., .040, 0.), (.470, .080, .476))
    for i in range(62):
        angle = rng.uniform(0, 2 * pi)
        x, z = rng.uniform(-.17, .17), rng.uniform(-.17, .17)
        h = .076 + .135 * (1. - (x * x + z * z) / .072) * rng.uniform(.42, 1.)
        dx, dz = cos(angle) * .087, sin(angle) * .087
        w = rng.uniform(.018, .044)
        a = (x - dx, h, z - dz)
        b = (x + dx, h + .023, z + dz)
        quad = (a, b, (b[0] - dz * w * 5., b[1], b[2] + dx * w * 5.),
                (a[0] - dz * w * 5., a[1] + .016, a[2] + dx * w * 5.))
        model.quad(kraft if i % 4 else dark, quad)
        model.quad(kraft, tuple(reversed(quad)))
    return model


def pack_bench(folder):
    model = Model("corrugated194-pack-bench", folder)
    paint = coat(model, "Pack bench enamel", "teal")
    timber = coat(model, "Sealed butcher block worktop", "birch")
    steel = coat(model, "Brushed feet and corner braces", "steel")
    dark = coat(model, "Matte paper roll and dispenser guards", "rubber")
    for x in (-.377, .377):
        for z in (-.306, .299):
            model.box(steel, (x, .021, z), (.102, .042, .105))
            model.box(paint, (x, .430, z), (.067, .792, .072))
        model.box(paint, (x, .308, .014), (.057, .065, .621))
    model.box(paint, (0., .316, .298), (.800, .067, .056))
    model.box(paint, (0., .814, .295), (.869, .065, .074))
    model.box(timber, (0., .854, -.035), (.888, .052, .684))
    model.box(paint, (0., 1.100, .338), (.844, .380, .053))
    front_card(model, card(model, "pack"), -.039, 1.225, .308, .717, .110)
    for x in (-.340, .340):
        model.box(paint, (x, 1.056, .369), (.038, .211, .088))
    axle(model, steel, (0., 1.020, .378), 0, .732, .021, 12)
    axle(model, dark, (-.044, 1.020, .378), 0, .295, .073, 16)
    for z in (-.313, .299):
        rod(model, steel, (-.379, .722, z), (-.282, .832, z), .011, .011, 6)
        rod(model, steel, (.379, .722, z), (.282, .832, z), .011, .011, 6)
    return model


def carton_body(model, kraft, corrugated):
    model.box(kraft, (0., .006, 0.), (.412, .012, .308))
    for z in (-.150, .150):
        model.box(kraft, (0., .114, z), (.412, .218, .014))
        model.box(corrugated, (0., .221, z), (.411, .008, .013))
    for x in (-.199, .199):
        model.box(kraft, (x, .114, 0.), (.014, .218, .308))
        model.box(corrugated, (x, .221, 0.), (.013, .008, .307))
    front_card(model, card(model, "preserves"), 0., .120, -.158, .350, .103)


def sealed_carton(folder):
    model = Model("corrugated194-sealed-carton", folder)
    kraft = coat(model, "Folded printed kraft board", "kraft")
    corrugated = coat(model, "Dark fold joints", "creased")
    tape = model.material("Fibred paper tape", (.49, .27, .106), .72)
    carton_body(model, kraft, corrugated)
    for x in (-.104, .104):
        model.box(kraft, (x, .227, 0.), (.205, .012, .311))
    model.box(tape, (0., .234, 0.), (.065, .004, .313))
    for z in (-.157, .157):
        model.box(tape, (0., .216, z), (.065, .033, .003))
    return model


def preserves_insert(folder):
    model = Model("corrugated194-preserves-insert", folder)
    kraft = coat(model, "Flat liner and open packing flaps", "kraft")
    corrugated = coat(model, "Cut edges and fold scores", "creased")
    glass = model.material("Dark red preserves in glass", (.36, .080, .04), .36)
    cap = model.material("Pressed gold jar lids", (.73, .56, .247), .48, .32)
    band = model.material("Cream printed jar band", (.70, .63, .47), .79)
    carton_body(model, kraft, corrugated)
    divider = model.material("Interior transit divider", (.35, .24, .15), .84)
    model.box(divider, (0., .091, 0.), (.014, .155, .284))
    for x in (-.104, .104):
        axle(model, glass, (x, .135, -.003), 1, .246, .076, 18)
        axle(model, band, (x, .156, -.003), 1, .059, .077, 18)
        axle(model, cap, (x, .260, -.003), 1, .019, .073, 18)
    for side in (-1., 1.):
        z = side * .153
        flap = ((-.191, .219, z), (.191, .219, z),
                (.191, .294, z + side * .030), (-.191, .294, z + side * .030))
        model.quad(kraft, flap)
        model.quad(kraft, tuple(reversed(flap)))
    return model


def metadata(document, name):
    machine = name == "corrugated194-line"
    extras = {"metersPerUnit": 1, "publicFacing": "+X" if machine else "-Z"}
    if machine:
        extras.update(transferHeightM=BELT_HEIGHT, localFeedDirection="+Z",
                      offsetFromSignedAnchorM=LINE_SHIFT, lampM=STATUS_LIGHT)
    document["asset"].update(generator="Survival Lab Prairie Corrugated fixtures", extras=extras)


def verify_placements(report):
    for (x, y, z, width, depth, clearance), names in [
        (PALLET_SUPPORT, ("raw-sheets", "flat-cases")), (TRIM_SUPPORT, ("trim-fill",)),
        (BENCH_SUPPORT, ("sealed-carton", "preserves-insert")),
    ]:
        for name in names:
            item = report[f"corrugated194-{name}.glb"]
            low, high = item["bounds_min_m"], item["bounds_max_m"]
            assert low[1] == 0. and high[1] < clearance, (name, low, high)
            assert -width * .5 <= low[0] < high[0] <= width * .5, (name, low, high)
            assert -depth * .5 <= low[2] < high[2] <= depth * .5, (name, low, high)
            item["placement_m"] = (x, y, z)
    report["corrugated194-line.glb"].update(line_anchor_offset_m=LINE_SHIFT, lamp_m=STATUS_LIGHT,
                                           transfer_height_m=BELT_HEIGHT)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    report = {}
    with TemporaryDirectory(prefix="corrugated194-") as temp:
        folder = Path(temp)
        textures(folder)
        for builder, limits, supports in [
            (line, (1.147, 1.80, 2.850), ()), (raw_sheets, (.36, .16, .34), ()),
            (flat_cases, (.36, .17, .34), ()), (trim_bin, (.46, .69, .46), (TRIM_SUPPORT,)),
            (trim_fill, (.293, .257, .293), ()),
            (pack_bench, (.46, 1.30, .455), (BENCH_SUPPORT,)),
            (sealed_carton, (.25, .24, .19), ()), (preserves_insert, (.25, .30, .19), ()),
        ]:
            model = builder(folder)
            model.write(args.output, configure_scene=lambda doc: metadata(doc, model.name))
            path = args.output / f"{model.name}.glb"
            report[path.name] = verify(path, limits, supports)
    verify_placements(report)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
