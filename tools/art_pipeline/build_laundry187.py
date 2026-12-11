"""Original commercial laundry modules fitted to one-metre service-room cells.

Coordinates are metres. Floor models stand at Y=0, with local -Z facing
the operator. The loose linen models attach to the declared stock planes.
Drum linen turns about local Z behind either machine's glazed door.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import atan2, cos, hypot, inf, sin, tau
from pathlib import Path
from random import Random
from struct import iter_unpack, unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_retail154_sales import front_card
from build_woodworks import axle, turn
from build_workshop157_bench import enamel, finish, mapped


CART_DECK = .550
FOLD_DECK = .940
FOLD_SHELF = .292
CONTROLS = (.22, 1.14, -.424)
DRUMS = {"washer": (0., .62, -.355), "dryer": (0., .69, -.355)}


def brushed(x, y):
    return .34 * sin(1.93 * y + .07 * sin(.31 * x)) + .16 * sin(.35 * y)


def weave(x, y):
    return .42 * sin(x * 1.16) * cos(y * 1.41) + .18 * sin(y * .83 + x * .14)


def panel_print(folder, role, title, dark, accent):
    image = Image.new("RGB", (540, 124), dark)
    draw = ImageDraw.Draw(image)
    draw.rectangle((2, 2, 537, 121), outline=(141, 143, 135), width=3)
    draw.rounded_rectangle((12, 15, 157, 108), radius=7, fill=accent)
    draw.text((23, 24), title, fill=(250, 245, 226), font=ImageFont.load_default(size=42))
    draw.text((25, 76), "HOUSE LINEN", fill=(235, 228, 215),
              font=ImageFont.load_default(size=17))
    labels = ["LOAD", "RINSE", "EXTRACT"] if role == "washer" else ["LOAD", "TUMBLE", "COOL"]
    for index, label in enumerate(labels):
        x = 180 + 88 * index
        draw.ellipse((x, 29, x+13, 42), fill=(86, 119, 108), outline=(172, 190, 166))
        draw.text((x, 52), label, fill=(220, 216, 201), font=ImageFont.load_default(size=19))
    for x in (455, 487, 519):
        draw.rounded_rectangle((x, 76, x+13, 90), radius=3, fill=(153, 160, 146))
    image.resize((512, 128), Image.Resampling.LANCZOS).save(
        folder / f"{role}-controls.png", compress_level=9)


def marker(folder, name, title, subtitle, tone):
    image = Image.new("RGB", (360, 132), tone)
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((4, 4, 355, 127), radius=9, outline=(236, 228, 211), width=4)
    draw.text((22, 12), title, fill=(246, 238, 223), font=ImageFont.load_default(size=54))
    if subtitle:
        draw.text((25, 78), subtitle, fill=(227, 222, 204), font=ImageFont.load_default(size=22))
    image.resize((256, 128), Image.Resampling.LANCZOS).save(
        folder / f"{name}.png", compress_level=9)


def textures(folder):
    for name, tone, pattern, relief, roughness, metal, seed in (
        ("brushed", (176, 187, 188), brushed, .08, 126, 160, 18701),
        ("pearl", (218, 212, 191), enamel, .095, 153, 8, 18702),
        ("jade", (65, 104, 102), enamel, .09, 149, 18, 18703),
        ("oxblood", (143, 69, 63), weave, .20, 204, 0, 18704),
        ("toweling", (224, 222, 202), weave, .14, 210, 0, 18705),
        ("natural", (171, 158, 127), weave, .21, 218, 0, 18706),
    ):
        finish(folder, name, tone, pattern, relief, roughness, metal, seed)
    panel_print(folder, "washer", "WASH", (38, 56, 59), (39, 101, 104))
    panel_print(folder, "dryer", "DRY", (67, 52, 50), (130, 61, 52))
    marker(folder, "cart-mark", "SOILED", "RETURN ONLY", (111, 45, 40))
    marker(folder, "fold-mark", "CLEAN", "FOLD / COUNT", (40, 94, 81))
    perforated = Image.new("RGB", (256, 128), (85, 93, 95))
    draw = ImageDraw.Draw(perforated)
    for y in range(8, 128, 8):
        for x in range(4 + (y // 8 % 2) * 4, 256, 8):
            draw.ellipse((x - 1, y - 1, x + 2, y + 2), fill=(123, 130, 131))
            draw.ellipse((x - 1, y - 2, x + 2, y + 1), fill=(35, 44, 49))
    perforated.save(folder / "perforated.png", compress_level=9)


def printable(model, name, image, roughness=.72):
    return model.material(name, (1., 1., 1.), roughness, base=f"{image}.png")


def machine_shell(model, skin, steel, graphite, rubber, dry):
    total = 1.405 if dry else 1.265
    control_floor = 1.071 if dry else 1.040
    for x in (-.349, .349):
        for z in (-.286, .317):
            model.box(rubber, (x, .018, z), (.130, .036, .133))
            model.box(steel, (x, .047, z), (.105, .023, .110))
    round_corners(model, graphite, (0., .085, .012), (.872, .073, .766), .023)
    model.box(skin, (0., (.124 + total) / 2, .389), (.870, total - .124, .040))
    for side in (-1, 1):
        x = side * .421
        model.box(skin, (x, (.119 + total) / 2, .016), (.033, total - .119, .764))
        model.box(graphite, (x + side * .018, .169, .028), (.006, .013, .597))
        if dry:
            for y in (.221, .245, .269, .293, .317):
                model.box(graphite, (x + side * .019, y, .176), (.005, .010, .273))
    round_corners(model, skin, (0., total - .016, .012), (.886, .032, .811), .019)
    model.box(skin, (0., (control_floor + total) / 2, -.369),
              (.872, total - control_floor, .042))
    model.box(graphite, (0., .166, -.382), (.884, .078, .019))
    for x in (-.350, .350):
        axle(model, steel, (x, .174, -.395), 2, .005, .013, 10)
    # Independent base and upper fascia leave a real opening for the port.
    return control_floor


def face_around_port(model, mat, cy, radius, loft_top, z):
    spokes = [tau * i / 48 for i in range(48)]
    for x in (-.438, .438):
        for y in (.202, loft_top):
            spokes.append(atan2(y - cy, x) % tau)
    spokes.sort()
    unique = [a for i, a in enumerate(spokes) if not i or a - spokes[i-1] > 1e-6]

    def point(angle, r):
        return r*cos(angle), cy + r*sin(angle), z

    def border(angle):
        vx, vy = cos(angle), sin(angle)
        dx = .438 / abs(vx) if abs(vx) > 1e-8 else inf
        dy = (loft_top - cy) / vy if vy > 1e-8 else ((.202 - cy) / vy if vy < -1e-8 else inf)
        return point(angle, min(dx, dy))

    for a, b in zip(unique, unique[1:] + [unique[0]], strict=True):
        model.quad(mat, [point(a, radius), point(b, radius), border(b), border(a)])


def drum(model, role, steel, graphite, rubber):
    center = DRUMS[role]
    dry = role == "dryer"
    outer, throat = (.319, .262) if dry else (.297, .227)
    z = center[2]
    perforation = printable(model, "Perforated steel drum", "perforated", .70)
    turn(model, graphite, center, 2,
         [(-.065, throat), (-.065, outer - .015), (-.050, outer), (-.025, outer)], 40)
    turn(model, steel, center, 2,
         [(-.056, throat), (-.073, throat + .015), (-.070, outer - .018),
          (-.049, outer - .005)], 40)
    turn(model, rubber, center, 2,
         [(-.038, throat - .015), (-.065, throat - .011), (-.057, throat + .009)], 40)
    turn(model, perforation, center, 2,
         [(.184, throat - .019), (.040, throat - .009), (-.038, throat - .010)], 40)
    axle(model, graphite, (0., center[1], z + .186), 2, .009, throat - .015, 36)
    for angle in (.18, tau / 3 + .23, 2 * tau / 3 + .27):
        x = cos(angle) * (throat - .028)
        y = center[1] + sin(angle) * (throat - .028)
        rod(model, steel, (x, y, z + .160), (x, y, z + .002), .014, .012, 8)
    glazing = model.material("Smoked tempered door glass", (.13, .28, .29), .27)
    material = model.materials[glazing]
    material["pbrMetallicRoughness"]["baseColorFactor"][3] = .20
    material["alphaMode"] = "BLEND"
    turn(model, glazing, center, 2,
         [(-.044, 0.), (-.049, throat * .78), (-.061, throat - .018)], 40)
    for y in (center[1] - .115, center[1] + .116):
        model.box(graphite, (-outer + .010, y, z - .047), (.078, .062, .054))
        axle(model, steel, (-outer - .006, y, z - .074), 1, .058, .015, 10)
    pull = outer + .016
    model.box(graphite, (pull, center[1], z - .047), (.051, .204, .052))
    rod(model, steel, (pull, center[1] - .094, z - .078),
        (pull, center[1] + .083, z - .078), .016, .017, 10)
    return outer


def machine(folder, role):
    model = Model(f"laundry187-{role}", folder)
    dry = role == "dryer"
    skin = mapped(model, "Warm vitreous enamel" if dry else "Brushed stainless cabinet",
                  "pearl" if dry else "brushed", metallic=0. if dry else 1.)
    steel = model.material("Machine-turned satin stainless", (.52, .58, .60), .35, .61)
    graphite = model.material("Graphite trim and cavity", (.038, .053, .055), .65, .11)
    rubber = model.material("Compressed black rubber", (.032, .038, .035), .83)
    accent = model.material("Oxide red trim" if dry else "Blue-green extractor trim",
                            (.42, .115, .09) if dry else (.08, .275, .28), .46, .13)
    display = printable(model, "Original engraved cycle fascia", f"{role}-controls", .48)
    top = machine_shell(model, skin, steel, graphite, rubber, dry)
    outer = drum(model, role, steel, graphite, rubber)
    face_around_port(model, skin, DRUMS[role][1], outer - .009, top, -.386)

    model.box(graphite, (0., 1.145, -.392), (.866, .143, .024))
    front_card(model, display, 0., 1.149, -.406, .839, .126)
    model.box(graphite, (.215, 1.145, -.411), (.200, .049, .011))
    model.box(accent, (.215, 1.124, -.420), (.171, .010, .005))
    for x in (-.39, .39):
        axle(model, steel, (x, 1.128, -.410), 2, .010, .012, 8)

    if dry:
        model.box(graphite, (0., 1.296, -.395), (.720, .099, .013))
        for y in (1.266, 1.292, 1.318):
            for x in (-.173, .173):
                model.box(steel, (x, y, -.407), (.321, .009, .024))
        model.box(accent, (0., .147, -.400), (.582, .047, .014))
        model.box(graphite, (0., .141, -.418), (.155, .015, .037))
        axle(model, steel, (.153, 1.270, .385), 2, .115, .078, 18)
    else:
        model.box(accent, (0., 1.037, -.404), (.852, .045, .040))
        for i in range(3):
            x = -.283 + .269*i
            model.box(steel, (x, 1.253, .230), (.251, .021, .234))
            model.box(graphite, (x, 1.267, .292), (.151, .013, .022))
        for x in (-.213, .213):
            axle(model, steel, (x, 1.103, .406), 2, .101, .040, 12)
    return model


def cart(folder):
    model = Model("laundry187-soiled-cart", folder)
    steel = mapped(model, "Brushed washable steel", "brushed", metallic=1.)
    canvas = mapped(model, "Stitched red washable canvas", "oxblood", metallic=0.)
    tire = model.material("Black rubber caster treads", (.041, .053, .048), .79)
    light = model.material("Warm seam thread", (.62, .48, .32), .90)
    badge = printable(model, "Soiled-only cart identification", "cart-mark")
    for z in (-.280, .270):
        for x in (-.301, .301):
            axle(model, tire, (x, .066, z), 0, .051, .066, 18)
            axle(model, steel, (x, .066, z), 0, .060, .028, 12)
            model.box(steel, (x, .161, z), (.083, .101, .084))
        rod(model, steel, (-.318, .225, z), (.318, .225, z), .024, .024, 8)
    for side in (-1, 1):
        x = side * .322
        rod(model, steel, (x, .223, -.300), (x, .223, .292), .023, .023, 10)
        for z in (-.245, .246):
            rod(model, steel, (x, .220, z), (side * .356, .833, z*1.22), .022, .022, 10)
        rod(model, steel, (x, .221, .269), (side*.351, .493, -.258), .018, .018, 8)
    model.box(canvas, (0., CART_DECK - .023, .012), (.600, .046, .563))
    # Each side is rolled inward at the rim; the open centre accepts real loose stock.
    lower = [(-.288, CART_DECK, -.246), (.288, CART_DECK, -.246),
             (.288, CART_DECK, .276), (-.288, CART_DECK, .276)]
    upper = [(-.380, .883, -.327), (.380, .883, -.327),
             (.380, .883, .325), (-.380, .883, .325)]
    model.materials[canvas]["doubleSided"] = True
    for lo, ln, hi, hn in zip(lower, lower[1:]+lower[:1], upper, upper[1:]+upper[:1], strict=True):
        model.quad(canvas, (ln, lo, hi, hn))
        rod(model, steel, hi, hn, .018, .018, 10)
        rod(model, light, (hi[0], hi[1]-.035, hi[2]),
            (hn[0], hn[1]-.035, hn[2]), .004, .004, 6)
    for x in (-.329, .329):
        rod(model, steel, (x, .866, .298), (x, .988, .376), .019, .019, 10)
    rod(model, tire, (-.329, .988, .376), (.329, .988, .376), .030, .030, 12)
    model.box(canvas, (0., .742, -.302), (.385, .141, .030))
    front_card(model, badge, 0., .742, -.320, .326, .120)
    return model


def folding(folder):
    model = Model("laundry187-folding-station", folder)
    steel = mapped(model, "Brushed washable steel", "brushed", metallic=1.)
    jade = mapped(model, "Jade coated frame", "jade", metallic=0.)
    rubber = model.material("Black rubber pads", (.041, .053, .048), .79)
    badge = printable(model, "Clean folding and issue plaque", "fold-mark")
    laminate = model.material("Warm sanitary composite worktop", (.72, .74, .69), .45)
    for x in (-.392, .392):
        for z in (-.292, .296):
            round_corners(model, rubber, (x, .019, z), (.105, .038, .107), .010)
            model.box(jade, (x, .471, z), (.061, .878, .061))
        for y in (.259, .827):
            model.box(jade, (x, y, .006), (.064, .062, .621))
    for y in (.251, .819):
        model.box(jade, (0., y, .290), (.785, .057, .059))
    round_corners(model, steel, (0., FOLD_SHELF - .017, .031), (.814, .034, .557), .014)
    round_corners(model, laminate, (0., FOLD_DECK - .030, -.004), (.930, .060, .798), .023)
    model.box(steel, (0., .896, -.395), (.877, .024, .026))
    model.box(jade, (0., .831, -.289), (.735, .091, .043))
    for x in (-.375, .375):
        model.box(jade, (x, 1.018, .345), (.054, .182, .060))
    model.box(jade, (0., 1.030, .335), (.808, .172, .050))
    front_card(model, badge, -.227, 1.034, .307, .325, .119)
    model.box(steel, (0., 1.119, .334), (.831, .023, .058))
    for x in (.089, .188, .287):
        model.box(steel, (x, 1.024, .290), (.065, .022, .019))
    return model


def loft(model, mat, center, rings, phase=0., sides=24):
    rng = Random(501)
    angles = [tau*i/sides for i in range(sides)]
    wrinkles = [rng.uniform(.90, 1.09) for _ in angles]

    def point(row, i):
        dy, rx, rz, sx, sz = row
        a = angles[i] + phase
        return (center[0] + sx + rx*cos(a)*wrinkles[i],
                center[1] + dy, center[2] + sz - rz*sin(a)*wrinkles[i])

    for lo, hi in zip(rings, rings[1:]):
        for i in range(sides):
            j = (i+1) % sides
            if hi[1] == 0.:
                vertices = [point(lo, i), point(lo, j), point(hi, j), point(hi, i)]
            elif lo[1] == 0.:
                vertices = [point(hi, j), point(hi, i), point(lo, i), point(lo, j)]
            else:
                vertices = [point(lo, i), point(lo, j), point(hi, j), point(hi, i)]
            model.quad(mat, vertices, (i/sides, 0., (i+1)/sides, 1.))


def bundles(folder, role):
    model = Model(f"laundry187-{role}", folder)
    if role == "soiled-bundle":
        canvas = mapped(model, "Natural coarse woven laundry sack", "natural", metallic=0.)
        thread = model.material("Twisted cream cotton draw cord", (.75, .67, .50), .86)
        red = model.material("Soiled-linen cord tag", (.55, .16, .13), .81)
        loft(model, canvas, (0., 0., 0.),
             [(0., 0., 0., 0., 0.), (0., .146, .103, 0., 0.),
              (.052, .241, .170, .013, -.006), (.128, .232, .173, -.003, .009),
              (.188, .183, .146, -.021, .007), (.244, .085, .080, .025, .029),
              (.258, .065, .064, .037, .037), (.283, .099, .075, .047, .043),
              (.304, 0., 0., .050, .050)], .10)
        turn(model, thread, (.037, .260, .037), 1,
             [(-.009, .062), (-.008, .073), (.008, .073), (.009, .060)], 24)
        rod(model, thread, (.073, .263, -.017), (.152, .229, -.130), .009, .007, 10)
        rod(model, thread, (.084, .262, -.014), (.091, .220, -.157), .008, .007, 10)
        model.box(red, (.154, .223, -.133), (.048, .035, .017))
    else:
        linen = mapped(model, "Folded hotel terry linen", "toweling", metallic=0.)
        border = model.material("Sage woven hem", (.26, .39, .36), .88)
        for index, (dx, dz, width, depth, height) in enumerate((
            (.012, .010, .487, .321, .053),
            (-.014, -.007, .466, .331, .051),
            (.010, .006, .429, .304, .060),
            (-.018, -.031, .354, .261, .053),
        )):
            y = .052 * index
            round_corners(model, linen, (dx, y + height/2, dz), (width, height, depth), .028)
            model.box(border, (dx, y + .015, dz - depth/2 - .001), (width - .071, .008, .006))
    return model


def tumbling_linen(folder):
    model = Model("laundry187-drum-load", folder)
    linen = mapped(model, "Linen visible behind the drum door", "toweling", metallic=0.)
    blue = model.material("Blue woven housekeeping stripe", (.25, .42, .44), .78)
    profile = [
        (-.062, 0., 0., 0., 0.), (-.045, .093, .041, -.006, .001),
        (.018, .101, .051, .004, .003), (.063, .061, .034, .016, -.003),
        (.082, 0., 0., .023, -.005),
    ]
    scale = .91
    inset = [(y * scale, rx * scale, rz, x * scale, z) for y, rx, rz, x, z in profile]
    for i, (x, y, z) in enumerate(((-.075, -.086, .062), (.069, -.075, .056), (.034, .031, .094))):
        loft(model, linen if i != 1 else blue, (x * scale, y * scale, z),
             inset, i * tau/7, sides=18)
    return model


def inspect(path, on_floor):
    binary = path.read_bytes()
    length = unpack_from("<I", binary, 12)[0]
    doc = json.loads(binary[20:20+length])
    positions = [doc["accessors"][primitive["attributes"]["POSITION"]]
                 for primitive in doc["meshes"][0]["primitives"]]
    lower = [min(p["min"][axis] for p in positions) for axis in range(3)]
    upper = [max(p["max"][axis] for p in positions) for axis in range(3)]
    assert all(-.47 <= lower[i] <= upper[i] <= .47 for i in (0, 2)), (path.name, lower, upper)
    result = {"min": lower, "max": upper, "sha256": sha256(binary).hexdigest()}
    if on_floor:
        assert abs(lower[1]) < 1e-7, (path.name, lower)
    else:
        mesh_data = binary[28+length:]
        radius = 0.
        for p in positions:
            view = doc["bufferViews"][p["bufferView"]]
            start = view["byteOffset"]
            vertices = iter_unpack("<fff", mesh_data[start:start+view["byteLength"]])
            radius = max(radius, max(hypot(x, y) for x, y, _ in vertices))
        # The washer gasket has a 0.212 m throat and the recess narrows to 0.208 m.
        assert radius < .200 and .0 < lower[2] <= upper[2] < .18
        result["spinRadius"] = radius
    return result


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "assets" / "kits" / "models")
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="survival-lab-laundry187-") as temporary:
        folder = Path(temporary)
        textures(folder)
        models = [
            machine(folder, "washer"), machine(folder, "dryer"),
            cart(folder), folding(folder), bundles(folder, "soiled-bundle"),
            bundles(folder, "clean-linen"), tumbling_linen(folder),
        ]
        bounds = {}
        for model in models:
            def identify(doc):
                doc["asset"]["generator"] = "Survival Lab laundry 187"
                # The inherited builder includes empty arrays for untextured GLBs.
                if not doc.get("images"):
                    for key in ("images", "textures", "samplers"):
                        doc.pop(key, None)

            path = args.out / f"{model.name}.glb"
            model.write(args.out, configure_scene=identify)
            bounds[model.name] = inspect(path, model.name != "laundry187-drum-load")
    if args.evidence:
        args.evidence.mkdir(parents=True, exist_ok=True)
        metadata = {
            "boundsInMetres": bounds,
            "drumCentres": DRUMS,
            "controllerFace": CONTROLS,
            "cartDeck": (0., CART_DECK, 0.),
            "foldDeck": (0., FOLD_DECK, 0.),
            "cleanShelf": (0., FOLD_SHELF, .031),
        }
        (args.evidence / "bounds.json").write_text(json.dumps(metadata, indent=2) + "\n",
                                                   encoding="utf-8")


if __name__ == "__main__":
    main()
