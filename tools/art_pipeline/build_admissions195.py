"""Build original hospital admissions modules in metres with +Z facing patients."""

from argparse import ArgumentParser
import json
from math import cos, sin
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_postal185 import label, print_material, verify
from build_retail154_sales import clip, front_card, stream
from build_woodworks import profile_box
from build_workshop157_bench import enamel, finish, grain, mapped


WORKTOP = .825
TRANSACTION_TOP = 1.040
SEAT_TOP = .482
LOW_TOP = (0., WORKTOP, -.004, .875, .730, .30)
HIGH_TOP = (0., TRANSACTION_TOP, .265, .867, .244, .20)
CHAIR_SEAT = (0., SEAT_TOP, .039, .42, .366, .30)
PATIENT_KNEE_BAY = (-.385, .385, .732, -.045, .415)
CLERK_KNEE_BAY = (-.164, .394, .710, -.415, .142)


def mineral(x, y):
    return .19 * sin(x * 2.43 + y * 1.31) + .11 * cos(x * 1.51 - y * 2.71)


def upholstery(x, y):
    return .18 * sin(x * 2.21) * cos(y * 2.07) + .16 * sin(x * .39 + y * .58)


def textures(folder):
    for name, base, pattern, relief, roughness, metal, seed in [
        ("solid", (207, 198, 172), mineral, .07, 150, 0, 19510),
        ("ash", (180, 146, 101), grain, .12, 168, 0, 19511),
        ("green", (54, 99, 91), enamel, .09, 166, 0, 19512),
        ("seat", (72, 113, 103), upholstery, .14, 171, 0, 19513),
    ]:
        finish(folder, name, base, pattern, relief, roughness, metal, seed)

    image = Image.new("RGB", (448, 128), (30, 64, 61))
    draw = ImageDraw.Draw(image)
    draw.rectangle((3, 3, 444, 124), outline=(99, 142, 129), width=4)
    draw.rounded_rectangle((34, 31, 79, 93), radius=6, outline=(233, 224, 190), width=5)
    for y in (47, 59, 72):
        draw.line((45, y, 67, y), fill=(233, 224, 190), width=4)
    label(draw, "CHECK IN", (260, 65), 56, (233, 224, 190))
    image.save(folder / "admissions-contact.png")

    image = Image.new("RGB", (256, 176), (32, 48, 51))
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, 256, 29), fill=(46, 85, 79))
    draw.rectangle((14, 46, 72, 156), fill=(125, 146, 131))
    for y, end in [(46, 233), (69, 212), (92, 234), (115, 196), (138, 220)]:
        draw.rectangle((89, y, end, y + 11), fill=(74, 102, 98))
    image.save(folder / "admissions-terminal.png")


def counter_materials(model):
    return (
        mapped(model, "Matte mineral solid surface", "solid", metallic=0.),
        mapped(model, "Sealed pale ash veneer", "ash", metallic=0.),
        mapped(model, "Washable muted green casework", "green", metallic=0.),
        model.material("Charcoal recesses and durable kick panels", (.060, .085, .078), .72),
    )


def worktop(model, stone, top, z, width, depth):
    """A solid-surface top with softened upper and lower edges."""
    width, depth = width / 2, depth / 2
    outlines = []
    for inset, y in [(.013, top - .052), (0., top - .037), (0., top - .013), (.013, top)]:
        w, d = width - inset, depth - inset
        trim = .029 - inset * .4
        outlines.append([
            (x, y, local_z + z) for x, local_z in [
                (-w + trim, d), (w - trim, d), (w, d - trim), (w, -d + trim),
                (w - trim, -d), (-w + trim, -d), (-w, -d + trim), (-w, d - trim),
            ]
        ])
    for lower, upper in zip(outlines, outlines[1:]):
        for i in range(8):
            j = (i + 1) % 8
            model.quad(stone, [lower[i], lower[j], upper[j], upper[i]])
    for strip in [(0, 1, 4, 5), (1, 2, 3, 4), (5, 6, 7, 0)]:
        model.quad(stone, [outlines[-1][i] for i in strip])
        model.quad(stone, [outlines[0][i] for i in reversed(strip)])


def counter_low(folder):
    model = Model("admissions195-counter-low", folder)
    stone, ash, green, dark = counter_materials(model)
    for x in (-.437, .437):
        model.box(dark, (x, .030, -.029), (.094, .060, .692))
        round_corners(model, green, (x, .418, -.016), (.078, .718, .661), .014)
        round_corners(model, ash, (x, .413, .320), (.075, .695, .032), .008)
    model.box(dark, (0., .346, -.256), (.801, .534, .044))
    model.box(green, (0., .432, -.225), (.792, .579, .036))
    model.box(ash, (0., .728, -.200), (.783, .092, .082))
    worktop(model, stone, WORKTOP, -.004, .980, .842)
    return model


def public_contact(model, green, dark):
    model.box(dark, (0., .881, .391), (.443, .131, .024))
    model.box(green, (0., .884, .407), (.409, .109, .010))
    sign = print_material(model, "Patient-facing check-in marker", "admissions-contact")
    left, right, low, high, z = -.195, .195, .829, .939, .413
    model.quad(sign, [(left, low, z), (right, low, z), (right, high, z), (left, high, z)])


def clerical_props(model, dark):
    screen = print_material(model, "Clerk-facing generic registration interface", "admissions-terminal")
    shell = model.material("Warm graphite monitor casing", (.105, .143, .143), .53)
    key = model.material("Graphite keycaps", (.19, .216, .20), .68)
    forms = model.material("Paper and stack edges", (.80, .76, .64), .87)
    ink = model.material("Preprinted form lines", (.30, .42, .39), .82)
    x = .171
    model.box(dark, (x, WORKTOP + .010, -.048), (.161, .020, .132))
    rod(model, shell, (x, WORKTOP + .018, -.025), (x, .983, -.024), .018, .018, 10)
    round_corners(model, shell, (x, 1.063, -.051), (.334, .237, .049), .016)
    front_card(model, screen, x, 1.065, -.076, .303, .197)
    round_corners(model, shell, (x, WORKTOP + .011, -.274), (.284, .022, .100), .010)
    for y, z in [(WORKTOP + .024, -.300), (WORKTOP + .024, -.276), (WORKTOP + .024, -.252)]:
        for i in range(11):
            model.box(key, (x + .022 * (i - 5), y, z), (.016, .006, .017))
    round_corners(model, dark, (.359, WORKTOP + .013, -.267), (.061, .026, .084), .017)
    round_corners(model, dark, (-.258, WORKTOP + .012, -.168), (.272, .024, .234), .014)
    model.box(forms, (-.258, WORKTOP + .031, -.170), (.227, .014, .203))
    for i, width in enumerate((.171, .168, .132, .167, .153)):
        model.box(ink, (-.258, WORKTOP + .039, -.225 + i * .023), (width, .0015, .004))
    model.box(shell, (-.173, WORKTOP + .045, -.195), (.013, .010, .118))


def counter_high(folder):
    model = Model("admissions195-counter-high", folder)
    stone, ash, green, dark = counter_materials(model)
    model.box(dark, (0., .045, .256), (.917, .090, .222))
    round_corners(model, green, (0., .425, .256), (.934, .707, .207), .024)
    round_corners(model, ash, (0., .442, .349), (.860, .586, .051), .013)
    model.box(green, (0., .191, .379), (.799, .061, .018))
    model.box(dark, (-.319, .041, -.070), (.289, .082, .610))
    round_corners(model, green, (-.319, .425, -.045), (.288, .707, .639), .022)
    for y in (.227, .432, .635):
        model.box(dark, (-.319, y, -.365), (.245, .189, .023))
        round_corners(model, green, (-.319, y, -.382), (.231, .175, .024), .009)
        model.box(dark, (-.319, y + .033, -.399), (.108, .024, .019))
    model.box(dark, (.439, .032, -.043), (.081, .064, .674))
    round_corners(model, green, (.439, .414, -.025), (.068, .724, .665), .015)
    model.box(ash, (.439, .409, -.366), (.062, .672, .027))
    model.box(ash, (.125, .749, -.117), (.552, .051, .054))
    worktop(model, stone, WORKTOP, -.004, .980, .842)
    round_corners(model, green, (0., .8915, .282), (.904, .133, .232), .024)
    model.box(ash, (0., .924, .383), (.843, .128, .023))
    worktop(model, stone, TRANSACTION_TOP, .265, .980, .320)
    public_contact(model, green, dark)
    clerical_props(model, dark)
    return model


def chair(folder):
    model = Model("admissions195-chair", folder)
    ash = mapped(model, "Sealed pale ash armrests", "ash", metallic=0.)
    green = mapped(model, "Muted green steel finish", "green", metallic=0.)
    pad = mapped(model, "Wipeable low sheen seat upholstery", "seat", metallic=0.)
    dark = model.material("Dark seams and rubber floor glides", (.061, .080, .073), .75)
    for x in (-.295, .295):
        for z in (-.263, .241):
            round_corners(model, dark, (x, .017, z), (.082, .034, .073), .013)
        rod(model, green, (x, .031, .241), (x, .423, .204), .022, .023, 10)
        rod(model, green, (x, .031, -.263), (x, .939, -.282), .023, .026, 10)
        model.box(green, (x, .329, -.002), (.044, .050, .490))
        rod(model, green, (x, .352, .143), (x, .651, .190), .020, .020, 10)
        round_corners(model, ash, (x, .665, -.001), (.096, .039, .421), .023)
    model.box(green, (0., .386, -.193), (.573, .048, .051))
    model.box(green, (0., .386, .168), (.573, .043, .051))
    round_corners(model, ash, (0., .417, .028), (.566, .054, .517), .032)
    round_corners(model, dark, (0., .449, .037), (.531, .015, .475), .028)
    round_corners(model, pad, (0., .464, .039), (.534, .036, .469), .032)
    profile_box(model, ash, (-.283, .283),
                [(.561, -.264), (.548, -.300), (.932, -.327), (.946, -.289)])
    profile_box(model, dark, (-.264, .264),
                [(.590, -.216), (.582, -.262), (.905, -.288), (.912, -.245)])
    profile_box(model, pad, (-.257, .257),
                [(.603, -.189), (.592, -.215), (.907, -.268), (.893, -.238)])
    return model


def verify_knee_bay(path, bounds):
    raw = path.read_bytes()
    size = unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20:20 + size])
    payload = raw[28 + size:]
    left, right, height, back, front = bounds
    for primitive in doc["meshes"][0]["primitives"]:
        vertices = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
        indices = [i for (i,) in stream(doc, payload, primitive["indices"], "<H")]
        for n in range(0, len(indices), 3):
            triangle = [vertices[i] for i in indices[n:n + 3]]
            free = clip(clip(clip(triangle, 0, left, right), 1, .001, height), 2, back, front)
            assert not free, (path.name, triangle)
    return [left, 0., back], [right, height, front]


def build(out):
    out.mkdir(parents=True, exist_ok=True)
    results = {}
    with TemporaryDirectory(prefix="admissions195-") as tmp:
        folder = Path(tmp)
        textures(folder)
        for builder, bounds, supports, knee_bay in [
            (counter_low, (.49, .825, .425), LOW_TOP, PATIENT_KNEE_BAY),
            (counter_high, (.49, 1.182, .425), HIGH_TOP, CLERK_KNEE_BAY),
            (chair, (.349, .97, .33), CHAIR_SEAT, None),
        ]:
            model = builder(folder)

            def describe(doc):
                doc["asset"].update(
                    generator="Survival Lab admissions millwork",
                    extras={"publicFacing": "+Z", "metersPerUnit": 1, "topContactM": supports[1]},
                )

            model.write(out, configure_scene=describe)
            path = out / f"{model.name}.glb"
            results[path.name] = verify(path, bounds, (supports,))
            if knee_bay is not None:
                results[path.name]["knee_bay_bounds_m"] = verify_knee_bay(path, knee_bay)
    return results


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    report = build(args.output)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
