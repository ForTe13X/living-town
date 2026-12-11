"""Build metre-scale Prairie Post fixtures with public fronts along local -Z.

The branded service counter, numbered locker wall, cubby bench, and open
dispatch shelves are independent one-cell modules. The plaque is flush
against its mounting plane at Z=0. Loose parcels sit on Y=0.
"""

from argparse import ArgumentParser
import json
from math import cos, sin
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_retail154_sales import clip, front_card, horizontal_area, stream
from build_transit177 import inspect
from build_woodworks import axle, profile_box
from build_workshop157_bench import enamel, finish, grain, mapped


INK = (23, 50, 48)
CREAM = (241, 228, 193)
BRONZE = (199, 153, 84)
MIST = (180, 206, 185)
DECKS = (.245, .710, 1.175, 1.640)
EPSILON = .00002
SUPPORTS = {
    "intake": ((.225, .940, -.20, .36, .30, .29),),
    "sorting": ((0., .940, -.238, .76, .35, .29),),
    "dispatch": tuple((0., y, 0., .78, .64, .36) for y in DECKS),
}


def label(draw, text, at, size, ink):
    draw.text(at, text, font=ImageFont.load_default(size=size), fill=ink, anchor="mm",
              stroke_width=1 if size > 62 else 0)


def prairie_mark(draw, at, radius):
    x, y = at

    def point(a, b):
        return (round(x + a * radius), round(y + b * radius))

    outline = [point(0, -1), point(.93, -.49), point(.93, .49),
               point(0, 1), point(-.93, .49), point(-.93, -.49)]
    draw.polygon(outline, fill=BRONZE)
    draw.polygon([point(-.65, -.32), point(.65, -.32), point(.65, .43),
                  point(-.65, .43)], fill=CREAM)
    line = max(2, int(radius * .10))
    draw.line((point(-.65, -.28), point(0, .16), point(.65, -.28)), fill=INK,
              width=line)
    draw.line((point(-.65, .42), point(-.25, .02)), fill=INK, width=line)
    draw.line((point(.65, .42), point(.25, .02)), fill=INK, width=line)


def graphics(folder):
    for filename, title, subtitle in [
        ("plaque", "PRAIRIE POST", "MAIL  /  PARCELS"),
        ("intake", "PARCELS", "DROP-OFF  /  COLLECTION"),
        ("lockers", "PARCEL LOCKERS", "COLLECTION"),
        ("sorting", "SORT BY ROUTE", "LETTERS  /  SMALL PARCELS"),
        ("dispatch", "DISPATCH", "OUTBOUND MAIL"),
    ]:
        if filename in ("plaque", "intake"):
            image = Image.new("RGB", (640, 192), INK)
            draw = ImageDraw.Draw(image)
            draw.rounded_rectangle((11, 11, 628, 180), 21, outline=BRONZE, width=3)
            prairie_mark(draw, (78, 92), 40)
            draw.line((138, 102, 595, 102), fill=BRONZE, width=3)
            label(draw, title, (365, 68), 61, CREAM)
            label(draw, subtitle, (365, 135), 31, MIST)
            image = image.resize((512, 128), Image.Resampling.LANCZOS)
        else:
            width = 1024
            height = 128 if filename == "sorting" else 168
            image = Image.new("RGB", (width, height), INK)
            draw = ImageDraw.Draw(image)
            middle = height // 2
            draw.rounded_rectangle((11, 11, width - 12, height - 12), 19,
                                   outline=BRONZE, width=3)
            prairie_mark(draw, (74, middle), 31)
            label(draw, title, (385, middle), 66, CREAM)
            draw.line((666, 25, 666, height - 26), fill=BRONZE, width=3)
            label(draw, subtitle, (836, middle), 34, MIST)
            image = image.resize((1024, 128), Image.Resampling.LANCZOS)
        image.save(folder / f"{filename}-sign.png")

    tags = Image.new("RGB", (640, 96), CREAM)
    draw = ImageDraw.Draw(tags)
    for i, text in enumerate(("01", "02", "03", "04", "05", "06", "07", "08")):
        draw.rounded_rectangle((i * 80 + 4, 12, i * 80 + 75, 84), 5,
                               outline=BRONZE, width=3)
        label(draw, text, (i * 80 + 40, 49), 43, INK)
    tags.resize((512, 64), Image.Resampling.LANCZOS).save(folder / "locker-tags.png")

    tags = Image.new("RGB", (640, 96), CREAM)
    draw = ImageDraw.Draw(tags)
    for i, (route, ink) in enumerate(zip(("LOCAL", "NORTH", "DEPOT", "HOLD"),
                                       (INK, (67, 78, 113), (135, 74, 49), (110, 81, 36)),
                                       strict=True)):
        draw.rectangle((i * 160, 0, i * 160 + 159, 14), fill=ink)
        label(draw, route, (i * 160 + 80, 54), 40, ink)
    tags.resize((512, 64), Image.Resampling.LANCZOS).save(folder / "route-tags.png")

    display = Image.new("RGB", (256, 80), (30, 53, 40))
    draw = ImageDraw.Draw(display)
    draw.rounded_rectangle((5, 6, 249, 73), 10, outline=(75, 109, 66), width=3)
    label(draw, "0.000 kg", (128, 41), 45, (196, 233, 147))
    display.resize((256, 64), Image.Resampling.LANCZOS).save(folder / "scale-display.png")

    address = Image.new("RGB", (455, 282), (234, 224, 194))
    draw = ImageDraw.Draw(address)
    draw.rectangle((8, 8, 446, 273), outline=(108, 91, 68), width=2)
    draw.rectangle((8, 8, 446, 53), fill=INK)
    prairie_mark(draw, (35, 30), 16)
    label(draw, "PRAIRIE  POST", (231, 32), 28, CREAM)
    for y, text, size in [(78, "DELIVER TO", 22), (116, "WREN BOOKSHOP", 36),
                          (152, "14 MEADOW LANE", 29), (185, "PRAIRIE DISTRICT", 27)]:
        label(draw, text, (222, y), size, INK)
    x = 45
    for width in (2, 5, 3, 6, 2, 3, 7, 4, 2, 8, 4, 6, 7, 3, 5, 3, 2, 8, 4,
                  3, 6, 2, 4, 7, 5, 3, 2, 6, 4, 3, 2, 6, 5, 3, 4, 7, 4, 2):
        draw.rectangle((x, 215, x + width, 249), fill=INK)
        x += width + 4
    address.resize((512, 256), Image.Resampling.LANCZOS).save(folder / "parcel-address.png")


def materials(folder):
    graphics(folder)
    finish(folder, "postal-cherry", (117, 79, 56), grain, .16, 131, 0, 18521)
    finish(folder, "postal-glaze", (50, 95, 85), enamel, .12, 132, 14, 18522)
    finish(folder, "postal-maple", (173, 137, 87), grain, .18, 157, 0, 18523)
    finish(folder, "postal-steel", (153, 161, 154), enamel, .08, 135, 171, 18524)

    def fibre(x, y):
        return .48 * sin(x * 1.36 + y * .16) + .29 * cos(y * 1.03 - x * 1.73)

    finish(folder, "postal-kraft", (177, 132, 77), fibre, .13, 219, 0, 18525)


def coated(model):
    return mapped(model, "Vitreous pine-green enamel", "postal-glaze", metallic=1.)


def bronze(model):
    return model.material("Satin brown bronze hardware", (.49, .30, .126), .44, .58)


def ink(model):
    return model.material("Dark seams and shoe pads", (.029, .045, .037), .80)


def print_material(model, name, file, roughness=.66):
    return model.material(name, (1., 1., 1.), roughness, base=f"{file}.png")


def sign(model, frame, purpose, x, y, z, width, height):
    round_corners(model, frame, (x, y, z), (width, height, .027), .010)
    panel = print_material(model, f"Prairie Post {purpose} vitreous legend", f"{purpose}-sign")
    front_card(model, panel, x, y, z - .014, width - .026, height - .020)


def tag(model, material, x, y, z, width, height, index, total):
    left, right = x - width / 2, x + width / 2
    bottom, top = y - height / 2, y + height / 2
    model.quad(material, ((right, bottom, z), (left, bottom, z),
                          (left, top, z), (right, top, z)),
               ((index + .018) / total, 0., (index + .982) / total, 1.))


def pull(model, material, x, y, z, width):
    for dx in (-width / 2, width / 2):
        rod(model, material, (x + dx, y, z), (x + dx, y, z - .023), .008, .008, 8)
    rod(model, material, (x - width / 2, y, z - .023),
        (x + width / 2, y, z - .023), .007, .007, 8)


def scale(model):
    dark = ink(model)
    steel = mapped(model, "Brushed stainless weighing tray", "postal-steel", metallic=1.)
    rubber = model.material("Graphite scale housing", (.066, .075, .070), .67)
    button = model.material("Ivory tare key", (.70, .68, .54), .62)
    screen = print_material(model, "Scale readout at rest", "scale-display", .61)
    x, z = -.255, -.10
    round_corners(model, dark, (x, .960, z), (.266, .040, .285), .020)
    profile_box(model, rubber, (x - .129, x + .129),
                [(.971, -.253), (1.022, -.204), (1.042, -.159), (1.042, .034), (.972, .040)])
    round_corners(model, steel, (x, 1.048, -.066), (.251, .019, .218), .019)
    model.quad(screen, ((x + .061, .981, -.245), (x - .076, .981, -.245),
                        (x - .076, 1.018, -.208), (x + .061, 1.018, -.208)))
    model.quad(button, ((x + .101, .989, -.238), (x + .075, .989, -.238),
                        (x + .075, 1.009, -.217), (x + .101, 1.009, -.217)))


def intake(folder):
    model = Model("postal185-intake", folder)
    wood = mapped(model, "Quartered cherry joinery", "postal-cherry", metallic=0.)
    top = mapped(model, "Oiled hard maple counter", "postal-maple", metallic=0.)
    green, metal, dark = coated(model), bronze(model), ink(model)
    round_corners(model, dark, (0., .045, .005), (.847, .090, .650), .022)
    model.box(wood, (0., .488, .016), (.856, .798, .646))
    model.box(dark, (0., .421, -.315), (.798, .564, .030))
    model.box(green, (0., .425, -.335), (.770, .514, .035))
    for x in (-.407, .407):
        model.box(wood, (x, .465, -.331), (.069, .704, .076))
        model.box(metal, (x, .450, -.370), (.012, .625, .008))
    for y in (.175, .712, .795):
        model.box(metal, (0., y, -.363), (.765, .012, .014))
    for x in (-.275, .275):
        for y in (.253, .609):
            axle(model, metal, (x, y, -.357), 2, .015, .011, 8)
    sign(model, metal, "intake", 0., .517, -.373, .686, .208)
    round_corners(model, wood, (0., .885, -.027), (.944, .055, .811), .030)
    round_corners(model, top, (0., .924, -.027), (.948, .032, .818), .026)
    model.box(metal, (0., .893, -.426), (.862, .012, .008))
    for x in (-.235, .235):
        model.box(dark, (x, .538, .342), (.386, .254, .017))
        model.box(wood, (x, .544, .361), (.364, .226, .027))
    model.box(wood, (0., .770, .350), (.828, .128, .035))
    pull(model, metal, 0., .773, -.338, .149)
    scale(model)
    for i in range(3):
        model.box(top, (.266 - i * .009, .942 + i * .005, .220), (.157, .004, .092))
    return model


def lockers(folder):
    model = Model("postal185-lockers", folder)
    green, metal, dark = coated(model), bronze(model), ink(model)
    glaze = mapped(model, "Mist green lock doors", "postal-glaze", metallic=0.)
    pale = model.material("Chalk cream ceramic locker fronts", (.60, .62, .48), .54)
    numbers = print_material(model, "Numbered ivory locker labels", "locker-tags")
    round_corners(model, dark, (0., .052, .039), (.905, .104, .474), .023)
    round_corners(model, green, (0., .985, .031), (.927, 1.804, .469), .022)
    model.box(dark, (0., .915, -.207), (.868, 1.568, .038))
    round_corners(model, metal, (0., 1.860, .018), (.941, .035, .499), .022)
    sign(model, metal, "lockers", 0., 1.770, -.224, .873, .149)
    for row, (low, high) in enumerate(((.142, .643), (.653, 1.046),
                                        (1.056, 1.365), (1.375, 1.680))):
        y, height = (low + high) / 2, high - low
        for column, x in enumerate((-.218, .218)):
            round_corners(model, metal, (x, y, -.233), (.422, height, .044), .013)
            round_corners(model, pale if (row + column) % 2 else glaze,
                          (x, y, -.256), (.380, height - .036, .022), .010)
            for dy in (-height * .31, height * .31):
                axle(model, metal, (x - .163, y + dy, -.267), 1, .042, .010, 8)
            axle(model, metal, (x + .128, y - .045, -.276), 2, .022, .024, 12)
            model.box(dark, (x + .128, y - .049, -.288), (.006, .019, .003))
            model.box(metal, (x - .010, y + .045, -.271), (.116, .077, .015))
            tag(model, numbers, x - .010, y + .045, -.279, .095, .057, 2 * row + column, 8)
            pull(model, metal, x + .025, y - .048, -.267, .081)
    return model


def work_feet(model, frame, foot, half_width, half_depth, top):
    for x in (-half_width, half_width):
        for z in (-half_depth, half_depth):
            model.box(foot, (x, .019, z), (.074, .038, .080))
            model.box(frame, (x, (.038 + top) / 2, z), (.056, top - .038, .060))


def sorting(folder):
    model = Model("postal185-sorting", folder)
    maple = mapped(model, "Solid maple work and pigeonholes", "postal-maple", metallic=0.)
    cherry = mapped(model, "Dark stained plywood edges", "postal-cherry", metallic=0.)
    green, metal, dark = coated(model), bronze(model), ink(model)
    paper = model.material("Banded cream mail bundles", (.74, .68, .50), .85)
    delivered = model.material("Muted red route bands", (.37, .083, .035), .74)
    tags = print_material(model, "Sorting destination cards", "route-tags")
    work_feet(model, green, dark, .405, .344, .896)
    for x in (-.405, .405):
        model.box(green, (x, .281, .016), (.056, .069, .664))
    model.box(green, (0., .299, .348), (.826, .071, .058))
    model.box(cherry, (0., .301, .067), (.748, .042, .438))
    model.box(green, (0., .810, .336), (.836, .078, .059))
    round_corners(model, cherry, (0., .902, -.040), (.924, .053, .801), .026)
    round_corners(model, maple, (0., .927, -.040), (.924, .026, .801), .026)
    model.box(cherry, (0., 1.279, .326), (.842, .678, .034))
    for x in (-.424, .424):
        model.box(cherry, (x, 1.281, .184), (.034, .682, .314))
    for x in (-.144, .144):
        model.box(maple, (x, 1.273, .185), (.020, .609, .288))
    for row, y in enumerate((.991, 1.194, 1.397, 1.600)):
        model.box(maple, (0., y - .013, .173), (.848, .026, .312))
        model.box(green, (0., y - .021, .010), (.836, .037, .020))
        if row == 3:
            continue
        for column, x in enumerate((-.282, 0., .282)):
            model.box(metal, (x, y - .025, -.004), (.118, .033, .012))
            tag(model, tags, x, y - .025, -.011, .108, .026, (row + column) % 4, 4)
            if (row + column) % 3 != 1:
                height = .024 + .009 * ((2 * row + column) % 4)
                model.box(paper, (x, y + height / 2, .117), (.194, height, .138))
                model.box(delivered, (x + .022, y + height / 2, .116),
                          (.025, height + .001, .142))
    sign(model, metal, "sorting", 0., 1.654, .177, .863, .121)
    return model


def dispatch(folder):
    model = Model("postal185-dispatch", folder)
    enamel_frame, metal, dark = coated(model), bronze(model), ink(model)
    board = mapped(model, "Dispatch decks of edged maple", "postal-maple", metallic=0.)
    metalwork = mapped(model, "Brushed dispatch shelf steel", "postal-steel", metallic=1.)
    names = print_material(model, "Dispatch destination tags", "route-tags")
    work_feet(model, enamel_frame, dark, .437, .373, 1.918)
    for x in (-.437, .437):
        for y in (.544, 1.013, 1.481):
            model.box(enamel_frame, (x, y, 0.), (.038, .026, .706))
        rod(model, metalwork, (x, .101, -.346), (x, 1.815, .343), .011, .011, 6)
    for row, y in enumerate(DECKS):
        model.box(board, (0., y - .017, 0.), (.832, .034, .718))
        model.box(enamel_frame, (0., y - .026, -.369), (.874, .059, .027))
        model.box(enamel_frame, (0., y + .035, .365), (.837, .103, .028))
        model.box(metal, (0., y - .028, -.386), (.211, .044, .009))
        tag(model, names, 0., y - .028, -.392, .196, .035, row, 4)
        for x in (-.399, .399):
            axle(model, metalwork, (x, y - .027, -.386), 2, .012, .009, 6)
    model.box(enamel_frame, (0., 1.898, .385), (.838, .075, .028))
    sign(model, metal, "dispatch", 0., 1.934, .356, .866, .159)
    return model


def top_card(model, mat, y, xmin, xmax, zmin, zmax):
    model.quad(mat, ((xmax, y, zmin), (xmin, y, zmin), (xmin, y, zmax), (xmax, y, zmax)))


def parcel(folder):
    model = Model("postal185-parcel", folder)
    kraft = mapped(model, "Natural kraft corrugate", "postal-kraft", metallic=0.)
    tape = model.material("Honey paper-reinforced parcel tape", (.46, .247, .089), .67)
    crease = model.material("Compressed corrugated score lines", (.25, .13, .049), .86)
    address = print_material(model, "Fictional Prairie Post addressed label", "parcel-address", .85)
    round_corners(model, kraft, (0., .102, 0.), (.300, .204, .238), .005)
    for z in (-.060, .060):
        round_corners(model, kraft, (0., .205, z), (.299, .006, .118), .004)
    model.box(tape, (0., .2085, 0.), (.287, .002, .042))
    for x in (-.149, .149):
        model.box(tape, (x, .173, 0.), (.002, .069, .041))
    for z in (-.119, .119):
        model.box(crease, (0., .025, z), (.282, .003, .002))
    top_card(model, address, .210, -.089, .071, -.087, .027)
    return model


def plaque(folder):
    model = Model("postal185-plaque", folder)
    cast = bronze(model)
    round_corners(model, cast, (0., .143, -.018), (.944, .286, .036), .020)
    sign(model, cast, "plaque", 0., .143, -.050, .897, .244)
    for x in (-.451, .451):
        for y in (.043, .243):
            axle(model, cast, (x, y, -.043), 2, .017, .011, 12)
    return model


def verify(path, limits, info):
    result = inspect(path, limits)
    raw = path.read_bytes()
    json_size = unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20:20 + json_size])
    payload = raw[28 + json_size:]
    faces = []
    for primitive in doc["meshes"][0]["primitives"]:
        points = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
        indices = [index for (index,) in stream(doc, payload, primitive["indices"], "<H")]
        faces.extend([points[i] for i in indices[n:n + 3]] for n in range(0, len(indices), 3))
    for x, y, z, width, depth, clearance in info:
        def clip_to_support(face, inset=0.):
            half_width, half_depth = width / 2 - inset, depth / 2 - inset
            return clip(clip(face, 0, x - half_width, x + half_width),
                        2, z - half_depth, z + half_depth)

        area = sum(horizontal_area(clip_to_support(face))
                   for face in faces if all(abs(p[1] - y) < EPSILON for p in face))
        assert abs(area - width * depth) < EPSILON, (path.name, y, area)
        for face in faces:
            interior = clip_to_support(face, EPSILON)
            assert not clip(interior, 1, y + EPSILON, y + clearance), (path.name, y, face)
    return {**result, "supports": [{"center_m": [x, y, z], "size_m": [width, depth],
                                     "clearance_m": clearance}
                                   for x, y, z, width, depth, clearance in info]}


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    audit = {}
    with TemporaryDirectory(prefix="postal185-") as temp:
        folder = Path(temp)
        materials(folder)
        for builder, limits in [
            (intake, (.48, 1.07, .48)), (lockers, (.48, 1.91, .48)),
            (sorting, (.48, 1.73, .48)), (dispatch, (.48, 2.02, .48)),
            (parcel, (.15, .210, .120)), (plaque, (.48, .286, .070)),
        ]:
            model = builder(folder)
            supports = SUPPORTS.get(builder.__name__, ())

            def metadata(doc):
                doc["asset"]["generator"] = "Survival Lab Prairie Post fixtures"
                doc["asset"]["extras"] = {"metersPerUnit": 1, "publicFacing": "-Z"}
                if builder == plaque:
                    doc["asset"]["extras"]["wallMountZ"] = 0.

            model.write(args.output, configure_scene=metadata)
            path = args.output / f"{model.name}.glb"
            audit[path.name] = verify(path, limits, supports)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
