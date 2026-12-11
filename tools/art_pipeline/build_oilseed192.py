"""Build original, metre-scale soybean receiving, press and split-output fixtures."""

from argparse import ArgumentParser
import json
from math import cos, exp, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_postal185 import label, verify
from build_retail154_sales import front_card
from build_woodworks import axle
from build_workshop157_bench import enamel, finish, mapped


INK = (26, 51, 48)
PAPER = (237, 225, 186)
SAFETY = (204, 159, 59)
MEAL_DECK = .34
OIL_DECK = .28
MEAL_SUPPORT = (0., MEAL_DECK, -.118, .56, .35, .19)
OIL_SUPPORT = (0., OIL_DECK, -.26, .38, .245, .31)
SACK_LOCATIONS = ((0., MEAL_DECK, -.118), (-.139, MEAL_DECK, -.118), (.139, MEAL_DECK, -.118))
OIL_CAN_LOCATION = (0., OIL_DECK, -.26)
PRESS_STATUS_LENS = (1.362, 1.135, -.38)


def signs(folder):
    for name, text, subtitle in [
        ("works", "PRAIRIE OILSEED", "MECHANICAL PRESS WORKS"),
        ("raw", "SOYBEANS", "RAW INTAKE"),
        ("control", "EXPELLER", "GUARDED DRIVE"),
        ("meal", "SOY MEAL", "COOL · BAG · DISPATCH"),
        ("oil", "CRUDE SOY OIL", "FILTERED COLLECTION"),
        ("can", "SOY OIL", "UNREFINED"),
        ("sack", "SOY MEAL", "PRESS LOT"),
    ]:
        art = Image.new("RGB", (512, 128), INK)
        draw = ImageDraw.Draw(art)
        draw.rounded_rectangle((6, 6, 506, 122), 9, outline=SAFETY, width=3)
        label(draw, text, (256, 49), 48, PAPER)
        label(draw, subtitle, (256, 98), 23, PAPER)
        art.save(folder / f"{name}.png")


def textures(folder):
    finish(folder, "green-enamel", (60, 108, 99), enamel, .12, 151, 45, 192006)
    finish(folder, "safety-enamel", (188, 150, 58), enamel, .13, 141, 31, 192008)
    finish(folder, "steel", (142, 152, 149), lambda x, y: .2 * cos(x * 1.2) + .1 * sin(y * .17),
           .15, 128, 187, 192009)
    finish(folder, "kraft", (160, 129, 79), lambda x, y: .34 * cos(x * .61) * sin(y * 1.17),
           .23, 192, 0, 192010)
    finish(folder, "soy-leaf", (88, 117, 54), leaf_veins, .125, 166, 0, 192011)
    signs(folder)


def leaf_veins(x, y):
    u, v = x / 255, y / 127
    distance = u + v - 1.
    midrib = .88 * exp(-950 * distance * distance)
    branches = .29 * cos((u - v - .85 * abs(distance)) * 31) * exp(-7 * abs(distance))
    return midrib + branches + .16 * cos(x * .17 + y * .25)


def label_material(model, name):
    return model.material(f"{name.title()} enamel label", (1., 1., 1.), .57, base=f"{name}.png")


def frame(model, green, width, depth, deck):
    for x in (-width * .43, width * .43):
        for z in (-depth * .42, depth * .42):
            model.box(green, (x, .019, z), (.104, .038, .102))
            model.box(green, (x, deck * .5, z), (.054, deck, .058))
    model.box(green, (0., deck - .025, 0.), (width, .05, depth))


def hopper(model, mat, center, top, depth, bottom, base_y, lip_y):
    x, z = center
    low = [(x - bottom/2, base_y, z - bottom/2), (x - bottom/2, base_y, z + bottom/2),
           (x + bottom/2, base_y, z + bottom/2), (x + bottom/2, base_y, z - bottom/2)]
    high = [(x - top/2, lip_y, z - depth/2), (x - top/2, lip_y, z + depth/2),
            (x + top/2, lip_y, z + depth/2), (x + top/2, lip_y, z - depth/2)]
    for i in range(4):
        j = (i + 1) % 4
        panel = (low[i], low[j], high[j], high[i])
        model.quad(mat, panel)
        # Double the folded sheet with inward normals, at an actual thickness.
        inside = tuple((x + (a - x) * .953, y + .011, z + (b - z) * .953) for a, y, b in reversed(panel))
        model.quad(mat, inside)
    for sx in (-1, 1):
        model.box(mat, (x + sx * top/2, lip_y, z), (.035, .032, depth + .025))
        model.box(mat, (x, lip_y, z + sx * depth/2), (top, .032, .035))


def intake(folder):
    model = Model("oilseed192-intake", folder)
    green = mapped(model, "Blue-green steel frame", "green-enamel", metallic=1.)
    steel = mapped(model, "Folded galvanized receiving hopper", "steel", metallic=1.)
    label = label_material(model, "raw")
    frame(model, green, .85, .84, .28)
    hopper(model, steel, (0., .02), .76, .68, .25, .38, .91)
    model.box(steel, (0., .333, .02), (.251, .106, .251))
    for x in (-.317, .317):
        for z in (-.27, .30):
            model.box(green, (x, .489, z), (.036, .436, .043))
    model.box(green, (0., .80, -.343), (.55, .153, .066))
    front_card(model, label, 0., .807, -.378, .52, .126)
    for i in range(-4, 5):
        model.box(steel, (i * .081, .90, .02), (.016, .025, .635))
    for z in (-.243, .22):
        model.box(steel, (0., .901, z), (.694, .027, .026))
    return model


def press(folder):
    model = Model("oilseed192-press", folder)
    green = mapped(model, "Worn blue-green powder coat", "green-enamel", metallic=1.)
    yellow = mapped(model, "Safety-yellow belt enclosure", "safety-enamel", metallic=1.)
    steel = mapped(model, "Brushed zinc and milled steel", "steel", metallic=1.)
    shadow = model.material("Motor iron and cooling slots", (.095, .12, .11), .66, .28)
    amber = model.material("Opaque amber oil sight vial", (.78, .39, .099), .36, .08)
    stop = model.material("Mushroom stop button", (.67, .054, .026), .42)
    label = label_material(model, "control")
    for x in (-1.08, 1.04):
        for z in (-.64, .64):
            model.box(shadow, (x, .035, z), (.187, .07, .21))
            model.box(green, (x, .34, z), (.125, .55, .120))
    model.box(green, (0., .61, 0.), (2.40, .14, 1.51))
    model.box(green, (0., .315, .58), (2.26, .083, .093))
    model.box(green, (0., .315, -.58), (2.26, .083, .093))

    for x in (-.49, .43, .74):
        model.box(green, (x, .758, .04), (.146, .160, .358))
        for z in (-.102, .182):
            axle(model, steel, (x, .844, z), 1, .018, .029, 6)
    model.box(green, (-.98, .749, .04), (.42, .138, .31))
    model.box(green, (1.11, .842, -.40), (.094, .34, .111))
    axle(model, steel, (.12, 1.03, .04), 0, 1.24, .189, 24)
    for x in [-.49, -.30, -.08, .17, .43, .74]:
        axle(model, green, (x, 1.03, .04), 0, .062, .237, 18)
    axle(model, shadow, (-.97, 1.03, .04), 0, .44, .23, 20)
    for x in (-1.14, -1.08, -1.02, -.96, -.90, -.84):
        axle(model, green, (x, 1.03, .04), 0, .024, .24, 18)
    model.box(yellow, (-.711, 1.08, .04), (.26, .64, .54))
    hopper(model, steel, (-.30, .04), .63, .58, .24, 1.24, 1.83)
    model.box(green, (-.30, 1.855, .04), (.67, .06, .61))
    model.box(steel, (-.30, 1.893, .027), (.55, .020, .466))
    for x in (-.46, -.14):
        axle(model, green, (x, 1.898, .264), 0, .079, .018, 10)
    for x in (-.48, -.12):
        model.box(steel, (x, 1.911, -.143), (.073, .018, .036))
    model.box(shadow, (.55, 1.02, -.35), (1.06, .43, .34))
    for x in [.12, .24, .36, .48, .60, .72, .84, .96]:
        model.box(yellow, (x, 1.02, -.531), (.032, .385, .028))
    model.box(green, (.63, .87, .55), (.47, .43, .32))
    model.box(steel, (.63, .673, .723), (.50, .088, .36))

    for x in (.15, .28, .41, .54, .67):
        model.box(steel, (x, .46, -.73), (.032, .20, .27))
    rod(model, steel, (.43, .80, -.12), (.43, .58, -.61), .024, .024)
    rod(model, steel, (.43, .58, -.61), (.77, .58, -.61), .026, .026)
    axle(model, amber, (.77, .52, -.61), 1, .157, .035)

    model.box(green, (1.16, 1.22, -.40), (.32, .40, .55))
    model.quad(label, ((1.326, 1.23, -.15), (1.326, 1.23, -.65),
                       (1.326, 1.403, -.65), (1.326, 1.403, -.15)))
    axle(model, stop, (1.336, 1.137, -.53), 0, .053, .044)
    axle(model, shadow, (1.333, 1.135, -.38), 0, .047, .040)
    return model


def meal(folder):
    model = Model("oilseed192-meal-packout", folder)
    green = mapped(model, "Bag station steel", "green-enamel", metallic=1.)
    steel = mapped(model, "Weigh deck and bag chute", "steel", metallic=1.)
    frame(model, green, .87, .87, MEAL_DECK - .020)
    model.box(steel, (0., MEAL_DECK - .010, -.118), (.73, .020, .50))
    for x in [-.343, .343]:
        model.box(green, (x, .785, .332), (.054, 1.56, .063))
    hopper(model, steel, (0., .245), .64, .34, .18, .91, 1.19)
    axle(model, steel, (0., .843, .246), 1, .154, .092, 18)
    model.box(green, (0., 1.406, .24), (.73, .193, .18))
    front_card(model, label_material(model, "meal"), 0., 1.422, .147, .69, .153)
    return model


def oil(folder):
    model = Model("oilseed192-oil-tank", folder)
    steel = mapped(model, "Tinned filter and tank bands", "steel", metallic=1.)
    green = mapped(model, "Filter stand enamel", "green-enamel", metallic=1.)
    brass = model.material("Valve hardware", (.52, .32, .109), .39, .45)
    amber = model.material("Tank sight glass", (.70, .342, .071), .37, .10)
    frame(model, green, .87, .86, OIL_DECK - .028)
    for x in (-.36, .36):
        model.box(green, (x, .74, .348), (.046, .93, .050))
    for z in (.028, .302):
        model.box(green, (0., .275, z), (.70, .049, .085))
    model.box(green, (0., .967, .361), (.732, .050, .062))
    axle(model, steel, (0., .785, .165), 1, .99, .278, 24)
    for y in [.37, .61, .99, 1.25]:
        axle(model, green, (0., y, .165), 1, .041, .285, 24)
    axle(model, steel, (0., 1.31, .165), 1, .07, .114, 16)
    for y in (.65, .90):
        rod(model, brass, (-.22, y, .028), (-.24, y, -.151), .017, .017)
    rod(model, brass, (-.24, .60, -.13), (-.24, .95, -.13), .031, .031)
    rod(model, amber, (-.24, .65, -.151), (-.24, .90, -.151), .025, .025)
    # The tap's downward nozzle aligns with the can neck on the collection deck.
    tap_x, tap_z = OIL_CAN_LOCATION[0] + .054, OIL_CAN_LOCATION[2] - .012
    rod(model, brass, (tap_x, .666, -.094), (tap_x, .666, tap_z), .024, .024)
    axle(model, brass, (tap_x, .698, -.206), 1, .040, .060, 16)
    axle(model, brass, (tap_x, .633, tap_z), 1, .067, .028, 16)
    model.box(green, (0., 1.129, -.134), (.54, .138, .038))
    front_card(model, label_material(model, "oil"), 0., 1.133, -.155, .516, .123)
    model.box(steel, (0., OIL_DECK - .014, -.26), (.64, .028, .33))
    return model


def sack(folder):
    model = Model("oilseed192-meal-sack", folder)
    kraft = mapped(model, "Meal bag paper", "kraft", metallic=0.)
    seam = model.material("Stitched closure", (.35, .26, .15), .85)
    stamp = model.material("Bag lot stencil", (1., 1., 1.), .86, base="sack.png")

    def ring(y, w, d, chamfer):
        return [(-w + chamfer, y, d), (w - chamfer, y, d), (w, y, d - chamfer),
                (w, y, -d + chamfer), (w - chamfer, y, -d), (-w + chamfer, y, -d),
                (-w, y, -d + chamfer), (-w, y, d - chamfer)]

    profile = [ring(0., .109, .072, .022), ring(.030, .1335, .0855, .025),
               ring(.109, .128, .084, .025), ring(.148, .101, .070, .022)]
    for lower, upper in zip(profile, profile[1:]):
        for i in range(len(lower)):
            j = (i + 1) % len(lower)
            model.quad(kraft, (lower[i], lower[j], upper[j], upper[i]))
    for face in ((0, 1, 4, 5), (1, 2, 3, 4), (5, 6, 7, 0)):
        model.quad(kraft, tuple(profile[-1][i] for i in face))
        model.quad(kraft, tuple(profile[0][i] for i in reversed(face)))
    model.quad(stamp, ((.076, .1485, -.045), (-.076, .1485, -.045),
                       (-.076, .1485, .031), (.076, .1485, .031)))
    model.box(seam, (0., .074, -.086), (.222, .010, .023))
    for x in [-.091, -.065, -.039, -.013, .013, .039, .065, .091]:
        model.box(kraft, (x, .079, -.096), (.011, .005, .003))
    return model


def oil_can(folder):
    model = Model("oilseed192-crude-oil-can", folder)
    yellow = mapped(model, "Crude oil collection can enamel", "safety-enamel", metallic=1.)
    green = mapped(model, "Spout and stamped carry handle", "green-enamel", metallic=1.)
    round_corners(model, yellow, (0., .116, 0.), (.190, .232, .145), .012)
    axle(model, green, (.054, .247, -.012), 1, .030, .028, 12)
    frame_start = (-.029, .239, .025)
    frame_end = (-.029, .277, .025)
    rod(model, green, frame_start, frame_end, .011, .011)
    rod(model, green, frame_end, (.047, .277, .025), .011, .011)
    rod(model, green, (.047, .277, .025), (.047, .241, .025), .011, .011)
    front_card(model, label_material(model, "can"), 0., .129, -.075, .159, .098)
    return model


def sign(folder):
    model = Model("oilseed192-sign", folder)
    green = mapped(model, "Painted facility nameplate", "green-enamel", metallic=1.)
    model.box(green, (0., .16, -.021), (1.74, .32, .042))
    front_card(model, label_material(model, "works"), 0., .162, -.044, 1.70, .296)
    return model


def row(folder):
    model = Model("oilseed192-soy-row", folder)
    stalk = model.material("Young soybean stems", (.16, .29, .085), .84)
    tip = mapped(model, "Grass-green new leaflets with veins", "soy-leaf", metallic=0.)
    leaf = model.material("Waxed green leaflets", (.75, .84, .68), 1.)
    pbr = model.materials[tip]["pbrMetallicRoughness"]
    model.materials[leaf]["pbrMetallicRoughness"].update({
        key: pbr[key] for key in ("baseColorTexture", "metallicRoughnessTexture")
    })
    model.materials[leaf].update({key: model.materials[tip][key] for key in ("normalTexture", "occlusionTexture")})
    pod = model.material("Ripening olive soybean pods", (.48, .51, .163), .90)
    rng = Random(192021)
    for z in [-.302, -.015, .287]:
        x = rng.uniform(-.063, .063)
        height = rng.uniform(.38, .51)
        rod(model, stalk, (x, .006, z), (x + .021, height, z), .009, .003, 6)
        model.box(stalk, (x, .012, z), (.026, .024, .025))
        for tier in range(3):
            y = height * (.44 + tier * .19)
            for blade in range(3):
                angle = tier * .7 + blade * 2 * pi / 3.
                dx, dz = cos(angle), sin(angle)
                end = (x + dx * .138, y + .056, z + dz * .138)
                left = (x + dx * .092 - dz * .040, y + .054, z + dz * .092 + dx * .040)
                right = (x + dx * .092 + dz * .040, y + .044, z + dz * .092 - dx * .040)
                base = (x, y, z)
                leaf_face = (base, left, end, right)
                model.quad(tip if tier == 2 else leaf, leaf_face)
                model.quad(leaf, tuple(reversed(leaf_face)))
            if tier < 2:
                rod(model, pod, (x - .022, y - .009, z + .027), (x - .048, y - .046, z + .038), .013, .009, 6)
    return model


def asset_metadata(doc, model_name):
    public_facing = "+X" if model_name == "oilseed192-press" else "-Z"
    extras = {"metersPerUnit": 1, "publicFacing": public_facing}
    if model_name == "oilseed192-press":
        extras["statusLensM"] = PRESS_STATUS_LENS
        extras["modelOffsetFromPressAnchorM"] = [0., 0., -.5]
    elif model_name == "oilseed192-meal-packout":
        extras["sackPlacementsM"] = SACK_LOCATIONS
    elif model_name == "oilseed192-oil-tank":
        extras["oilCanPlacementM"] = OIL_CAN_LOCATION
    doc["asset"].update({"generator": "Survival Lab Oilseed Works fixtures", "extras": extras})


def verify_stock_placements(report):
    for support, item, placements in [
        (MEAL_SUPPORT, "oilseed192-meal-sack.glb", SACK_LOCATIONS),
        (OIL_SUPPORT, "oilseed192-crude-oil-can.glb", (OIL_CAN_LOCATION,)),
    ]:
        x, y, z, width, depth, clearance = support
        low, high = [report[item][key] for key in ("bounds_min_m", "bounds_max_m")]
        assert low[1] == 0. and high[1] < clearance, (item, low, high)
        for place_x, place_y, place_z in placements:
            assert place_y == y
            assert x - width / 2 <= low[0] + place_x < high[0] + place_x <= x + width / 2
            assert z - depth / 2 <= low[2] + place_z < high[2] + place_z <= z + depth / 2
        report[item]["support_placements_m"] = placements
    sack = report["oilseed192-meal-sack.glb"]
    assert SACK_LOCATIONS[1][0] + sack["bounds_max_m"][0] < SACK_LOCATIONS[2][0] + sack["bounds_min_m"][0]
    report["oilseed192-press.glb"]["status_lens_m"] = PRESS_STATUS_LENS


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    report = {}
    with TemporaryDirectory(prefix="oilseed192-") as temp:
        folder = Path(temp)
        textures(folder)
        for builder, limits, supports in [
            (intake, (.44, .94, .45), ()), (press, (1.39, 1.92, .92), ()),
            (meal, (.44, 1.57, .45), (MEAL_SUPPORT,)),
            (oil, (.44, 1.35, .45), (OIL_SUPPORT,)),
            (sack, (.135, .149, .111), ()), (oil_can, (.097, .290, .077), ()),
            (sign, (.87, .32, .048), ()), (row, (.25, .57, .49), ()),
        ]:
            model = builder(folder)
            model.write(args.output, configure_scene=lambda doc: asset_metadata(doc, model.name))
            path = args.output / f"{model.name}.glb"
            report[path.name] = verify(path, limits, supports)
    verify_stock_placements(report)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
