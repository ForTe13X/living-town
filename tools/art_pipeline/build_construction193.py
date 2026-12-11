"""Build original, metre-scale recycled concrete and precast curb fixtures."""

from argparse import ArgumentParser
import json
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_oilseed192 import hopper
from build_postal185 import label, verify
from build_retail154_sales import front_card
from build_woodworks import axle
from build_workshop157_bench import enamel, finish, grain, mapped


BIN_CONTACT = (0., .085, .025)
BIN_SUPPORT = (*BIN_CONTACT, .716, .670, .45)
PALLET_CONTACT = (0., .145, 0.)
SLATS = (-.274, -.093, .093, .274)
PALLET_SUPPORTS = tuple((0., .145, z, .80, .132, .30) for z in SLATS)
CURE_CONTACT = (0., .390, 0.)
CURE_SUPPORT = (*CURE_CONTACT, .76, .76, .31)
KERB_OFFSETS = (-.118, .118)
LAMP = (1.405, 1.15, -.58)


def concrete_pattern(x, y):
    coarse = cos(x * 1.18 + .5 * cos(y * .37)) * sin(y * .93 + x * .24)
    dust = sin(x * .27 - y * .16) * cos(y * .42 + cos(x * .08))
    pits = max(0., cos(x * 1.82 + y * .23) * sin(y * .17 + x * .61)) ** 5
    return .34 * coarse + .48 * dust - .8 * pits


def textures(folder):
    sources = [
        ("oxide", (190, 94, 38), enamel, .18, 157, 34),
        ("ocean", (56, 105, 127), enamel, .13, 149, 35),
        ("yellow", (214, 163, 51), enamel, .12, 151, 25),
        ("steel", (136, 145, 143), lambda x, y: .29 * cos(x * 1.17) + .15 * sin(y * .32), .15, 139, 197),
        ("rubber", (60, 63, 58), lambda x, y: .38 * sin(y * .96) + .3 * concrete_pattern(x, y), .25, 207, 0),
        ("concrete", (158, 155, 143), concrete_pattern, .26, 199, 0),
        ("sand", (161, 144, 111), concrete_pattern, .16, 211, 0),
        ("timber", (137, 109, 75), grain, .18, 193, 0),
        ("kraft", (177, 155, 112), lambda x, y: .28 * sin(y * .57) * cos(x * .97), .20, 197, 0),
        ("canvas", (83, 102, 108), lambda x, y: .56 * cos(y * 1.35) * cos(x * 1.42), .32, 206, 0),
    ]
    for seed, (name, pigment, relief, amplitude, roughness, metallic) in enumerate(sources, 193070):
        finish(folder, name, pigment, relief, amplitude, roughness, metallic, seed)

    for name, title, subtitle, background in [
        ("site-recovery", "PRAIRIE RECOVERY", "RECLAIMED CONCRETE", (62, 48, 36)),
        ("site-precast", "PRAIRIE PRECAST", "CURB & ROAD PRODUCTS", (36, 60, 72)),
        ("crusher-plate", "JAW SCREEN", "GUARDED DRIVE", (62, 48, 36)),
        ("mixer-plate", "PAN MIXER", "CASTING CELL", (36, 60, 72)),
        ("binder-label", "CEMENT", "BINDER LOT", (104, 62, 44)),
        ("cover-label", "CURING", "KEEP COVERED", (36, 60, 72)),
    ]:
        image = Image.new("RGB", (512, 128), background)
        draw = ImageDraw.Draw(image)
        draw.rounded_rectangle((5, 5, 507, 123), 8, outline=(204, 159, 65), width=3)
        label(draw, title, (256, 45), 46, (242, 232, 204))
        label(draw, subtitle, (256, 94), 24, (242, 232, 204))
        image.save(folder / f"{name}.png")

    hazard = Image.new("RGB", (256, 128), (190, 143, 38))
    draw = ImageDraw.Draw(hazard)
    for x in range(-128, 256, 60):
        draw.polygon([(x, 127), (x + 28, 127), (x + 112, 0), (x + 84, 0)], fill=(48, 44, 36))
    hazard.save(folder / "hazard.png")


def coat(model, name, texture):
    return mapped(model, name, texture, metallic=1. if texture in {"oxide", "ocean", "yellow", "steel"} else 0.)


def print_plate(model, name, roughness=.63):
    return model.material(name, (1., 1., 1.), roughness, base=f"{name}.png")


def mounting_skid(model, paint, steel):
    for x in (-1.12, 1.12):
        for z in (-.648, .648):
            model.box(steel, (x, .029, z), (.204, .058, .192))
            model.box(paint, (x, .247, z), (.107, .378, .110))
            for dx in (-.066, .066):
                axle(model, paint, (x + dx, .065, z), 1, .022, .016, 6)
    for z in (-.614, .614):
        model.box(paint, (0., .206, z), (2.306, .082, .086))
    model.box(paint, (0., .450, 0.), (2.54, .11, 1.46))


def control(model, paint, steel, label_name):
    face = print_plate(model, label_name)
    red = model.material("Emergency stop head", (.69, .074, .038), .51)
    plain = model.material("Status bezel rubber", (.17, .18, .16), .63)
    model.box(paint, (1.10, .80, -.59), (.11, .59, .116))
    model.box(paint, (1.20, 1.145, -.61), (.36, .32, .48))
    model.quad(face, ((1.382, 1.187, -.391), (1.382, 1.187, -.829),
                      (1.382, 1.284, -.829), (1.382, 1.284, -.391)))
    axle(model, red, (1.395, 1.148, -.72), 0, .043, .043, 14)
    axle(model, plain, (1.394, 1.15, -.58), 0, .046, .035, 12)
    for z in (-.48, -.43):
        axle(model, steel, (1.388, 1.148, z), 0, .025, .016, 8)


def crusher(folder):
    model = Model("construction193-crusher", folder)
    paint = coat(model, "Abraded clay enamel over steel", "oxide")
    caution = coat(model, "Ochre guard angle", "yellow")
    steel = coat(model, "Brushed wear liners", "steel")
    rubber = coat(model, "Ribbed rubber discharge conveyor", "rubber")
    grit = coat(model, "Concrete feed fragments", "concrete")
    stripe = print_plate(model, "hazard")
    mounting_skid(model, paint, steel)

    model.box(paint, (-.44, .752, .04), (1.17, .50, 1.02))
    hopper(model, steel, (-.81, .05), .92, 1.05, .46, .98, 1.70)
    for z in (-.43, .53):
        model.box(paint, (-.81, 1.402, z), (.78, .145, .04))
    front_card(model, stripe, -.81, 1.422, -.453, .73, .103)
    for z in (-.31, -.13, .05, .23, .41):
        model.box(steel, (-.81, 1.692, z), (.82, .051, .035))
    for y, x, z, dims in [(1.66, -.97, -.03, (.22, .14, .18)), (1.65, -.67, .18, (.24, .11, .21))]:
        rock(model, grit, x, y - dims[1] * .5, z, *dims, Random(193168 + round(y * 100)))

    model.box(paint, (-.14, 1.075, -.49), (.51, .68, .19))
    for y in (.824, 1.32):
        model.box(caution, (-.14, y, -.60), (.50, .054, .032))
    for x in (-.32, -.20, -.08, .04):
        model.box(rubber, (x, 1.084, -.592), (.033, .36, .021))
    axle(model, paint, (-.37, 1.092, .56), 2, .34, .222, 20)
    for y in (.945, 1.06, 1.18, 1.29):
        model.box(steel, (-.37, y, .731), (.281, .023, .021))

    # Low discharge belt and guards slope within the signed pad.
    run = ((.04, .666), (1.28, 1.199))
    dx, dy = run[1][0] - run[0][0], run[1][1] - run[0][1]
    length = (dx * dx + dy * dy) ** .5
    at = lambda u, z, height=0.: (run[0][0] + u * dx, run[0][1] + u * dy + height, z)
    for z in (-.285, .315):
        rod(model, steel, at(0., z), at(1., z), .044, .044, 8)
        rod(model, caution, at(.1, z, .234), at(.90, z, .234), .025, .025, 8)
        for u in (.10, .50, .90):
            rod(model, caution, at(u, z), at(u, z, .234), .025, .025, 8)
    model.quad(rubber, (at(0., -.248), at(0., .277), at(1., .277), at(1., -.248)),
               (0., 0., length, 1.))
    for u in [i / 12 for i in range(1, 12)]:
        model.box(rubber, at(u, .014, .018), (.024, .034, .514))
    for u in (0., 1.):
        axle(model, rubber, at(u, .015, -.059), 2, .570, .075, 16)
    for u in (.22, .76):
        x, y, _ = at(u, .25)
        model.box(paint, (x, (y + .50) * .5, .25), (.080, y - .50, .078))
    control(model, paint, steel, "crusher-plate")
    return model


def pan(model, paint, steel, dark, x, z):
    low, high, size = .75, 1.37, .592
    for i in range(32):
        def at(j, radius, y):
            angle = j / 32 * 2 * pi
            return (x + radius * cos(angle), y, z + radius * sin(angle))

        next_i = (i + 1) % 32
        model.quad(paint, (at(i, size, low), at(i, size, high),
                           at(next_i, size, high), at(next_i, size, low)))
        model.quad(steel, (at(i, size, high), at(i, size - .045, high),
                           at(next_i, size - .045, high), at(next_i, size, high)))
        model.quad(steel, (at(i, size - .045, low), at(next_i, size - .045, low),
                           at(next_i, size - .045, high), at(i, size - .045, high)))
    axle(model, dark, (x, low - .020, z), 1, .042, size, 32)
    axle(model, steel, (x, 1.063, z), 1, .538, .091, 18)
    for a in (0., 2 * pi / 3, 4 * pi / 3):
        px, pz = x + .419 * cos(a), z + .419 * sin(a)
        rod(model, steel, (x, .923, z), (px, .943, pz), .028, .038, 8)
        axle(model, steel, (px, .901, pz), 1, .107, .064, 8)


def mixer(folder):
    model = Model("construction193-mixer", folder)
    paint = coat(model, "Petrol blue material-handling enamel", "ocean")
    steel = coat(model, "Oiled steel casting forms", "steel")
    dark = coat(model, "Dark mixer floor and grip", "rubber")
    caution = coat(model, "Safety yellow rails and handles", "yellow")
    mounting_skid(model, paint, steel)
    model.box(paint, (-.63, .641, .05), (1.04, .272, .94))
    pan(model, paint, steel, dark, -.63, .056)

    for x in (-1.20, -.03):
        model.box(paint, (x, 1.465, .060), (.086, .23, .115))
    model.box(caution, (-.615, 1.580, .060), (1.26, .085, .202))
    axle(model, steel, (-.63, 1.498, .06), 1, .105, .152, 16)
    # Fixed loose-grid guard retains sight of the pan and its agitator.
    for z in (-.335, -.13, .25, .439):
        width = 2. * max(0., .50 ** 2 - (z - .056) ** 2) ** .5
        model.box(caution, (-.63, 1.433, z), (width, .031, .025))
    model.box(paint, (.033, .917, .059), (.241, .154, .277))
    rod(model, steel, (.19, .910, .059), (.53, .729, .059), .039, .039, 8)

    # Two deep empty curb forms share a vibration bed and quick release clamps.
    model.box(paint, (.765, .615, .188), (.872, .201, .865))
    for z in (-.044, .399):
        model.box(dark, (.763, .720, z), (.82, .04, .310))
        for dz in (-.156, .156):
            model.box(steel, (.763, .800, z + dz), (.856, .177, .040))
        for x in (.332, 1.192):
            model.box(steel, (x, .800, z), (.045, .177, .345))
        for x in (.491, 1.030):
            model.box(caution, (x, .851, z + .191), (.084, .087, .065))
    control(model, paint, steel, "mixer-plate")
    return model


def floor_bin(folder):
    model = Model("construction193-bin", folder)
    grey = coat(model, "Weathered precast retaining wall", "concrete")
    wear = coat(model, "Steel loading lip", "steel")
    model.box(grey, (0., .0425, .025), (.916, .085, .790))
    for x in (-.417, .417):
        model.box(grey, (x, .324, .034), (.104, .478, .786))
        model.box(grey, (x, .551, .116), (.105, .052, .636))
    model.box(grey, (0., .327, .412), (.940, .485, .104))
    model.box(grey, (0., .557, .415), (.940, .073, .109))
    model.box(wear, (0., .046, -.376), (.752, .067, .024))
    for x in (-.294, .294):
        axle(model, wear, (x, .316, -.371), 2, .018, .036, 12)
    return model


def rock(model, mat, x, foot, z, width, height, depth, rng):
    angle_offset = rng.uniform(-pi, pi)
    angles = [angle_offset + i * pi / 3 for i in range(6)]
    radii = [rng.uniform(.76, 1.) for _ in angles]
    def ring(y, spread, shift):
        return [(x + shift + cos(a) * radius * width / 2 * spread, y,
                 z + sin(a) * radius * depth / 2 * spread) for a, radius in zip(angles, radii, strict=True)]

    rings = [ring(foot, .69, 0.), ring(foot + height * .54, 1., 0.),
             ring(foot + height, .51, width * .079)]
    for lower, upper in zip(rings, rings[1:]):
        for i in range(6):
            j = (i + 1) % 6
            model.quad(mat, (lower[i], upper[i], upper[j], lower[j]))
    for ring_points, top in [(rings[-1], True), (rings[0], False)]:
        for fan in ((0, 1, 2, 3), (3, 4, 5, 0)):
            face = tuple(ring_points[i] for i in fan)
            model.quad(mat, tuple(reversed(face)) if top else face)


def aggregate(folder, name, texture, seed, level, fragments, size):
    model = Model(f"construction193-{name}", folder)
    material = coat(model, f"{name.title()} mineral surfaces", texture)
    tint = model.material("Broken faces in raking light", (.39, .36, .31), .93)
    rng = Random(seed)
    segments = 12
    rx, rz = .305, .284

    def height(radius, angle):
        return level * (1. - radius) ** .81 * (1. + .11 * radius * cos(angle * 3. + .9))

    def ring(radius):
        points = []
        for i in range(segments):
            a = i / segments * pi * 2
            span = radius * (1. + .034 * sin(a * 3.))
            points.append((rx * span * cos(a), height(radius, a), rz * span * sin(a)))
        return points

    rings = [ring(radius) for radius in (1., .72, .36, .12)]
    for lower, upper in zip(rings, rings[1:]):
        for i in range(segments):
            j = (i + 1) % segments
            model.quad(material, (lower[i], upper[i], upper[j], lower[j]))
    for i in range(0, segments, 2):
        j, k = (i + 1) % segments, (i + 2) % segments
        model.quad(material, ((0., level, 0.), rings[-1][k], rings[-1][j], rings[-1][i]))
        model.quad(material, ((0., 0., 0.), rings[0][i], rings[0][j], rings[0][k]))

    for i in range(fragments):
        angle = i * 2.39996
        radius = .91 * ((i + .5) / fragments) ** .5
        chunk = size * rng.uniform(.58, 1.13)
        x, z = rx * cos(angle) * radius, rz * sin(angle) * radius
        y = max(0., height(radius, angle) - chunk * .20)
        rock(model, material if i % 6 else tint, x, y, z,
             chunk, chunk * rng.uniform(.48, .83), chunk * rng.uniform(.66, .99), rng)
    return model


def rubble(folder):
    return aggregate(folder, "rubble", "concrete", 193133, .221, 21, .164)


def graded(folder):
    return aggregate(folder, "graded", "concrete", 193134, .173, 60, .067)


def fines(folder):
    return aggregate(folder, "fines", "sand", 193135, .121, 85, .032)


def skid(model, wood):
    # Fork openings stay clear under the four slats.
    for x in (-.339, 0., .339):
        model.box(wood, (x, .0525, 0.), (.087, .105, .752))
    for z in SLATS:
        model.box(wood, (0., .125, z), (.878, .040, .139))


def pallet(folder):
    model = Model("construction193-pallet", folder)
    wood = coat(model, "Weathered timber load skid", "timber")
    skid(model, wood)
    return model


def binder(folder):
    model = Model("construction193-binder", folder)
    wood = coat(model, "Weathered timber load skid", "timber")
    paper = coat(model, "Kraft cement bag fabric", "kraft")
    stamp = print_plate(model, "binder-label", .85)
    skid(model, wood)
    for z in (-.174, .174):
        for x in (-.188, .188):
            round_corners(model, paper, (x, .208, z), (.354, .126, .307), .036)
            round_corners(model, paper, (x, .325, z), (.334, .109, .284), .035)
    round_corners(model, paper, (0., .434, .0), (.525, .113, .283), .045)
    y = .491
    model.quad(stamp, ((.188, y, -.086), (-.188, y, -.086), (-.188, y, .086), (.188, y, .086)))
    for x in (-.31, .31):
        model.box(wood, (x, .253, -.330), (.032, .185, .011))
    return model


def kerb_profile(model, material, x, z, offset):
    section = [(-.106, 0.), (.106, 0.), (.106, .235), (.085, .277),
               (-.061, .277), (-.106, .236)]
    end_a = [(x + a, y, z - offset) for a, y in section]
    end_b = [(x + a, y, z + offset) for a, y in section]
    for i in range(len(section)):
        j = (i + 1) % len(section)
        model.quad(material, (end_a[i], end_a[j], end_b[j], end_b[i]))
    for indices in ((0, 1, 4, 5), (1, 2, 3, 4)):
        model.quad(material, tuple(end_b[i] for i in indices))
        model.quad(material, tuple(end_a[i] for i in reversed(indices)))


def kerbs(folder):
    model = Model("construction193-kerbs", folder)
    stone = coat(model, "Drafted cast concrete curb faces", "concrete")
    kerb_profile(model, stone, 0., 0., .342)
    return model


def cure_rack(folder):
    model = Model("construction193-cure-rack", folder)
    blue = coat(model, "Petrol enamel cure-rack feet", "ocean")
    steel = coat(model, "Galvanized curing deck", "steel")
    for x in (-.359, .359):
        for z in (-.353, .353):
            model.box(steel, (x, .018, z), (.119, .036, .115))
            model.box(blue, (x, .190, z), (.074, .308, .072))
        model.box(blue, (x, .148, 0.), (.043, .081, .696))
    model.box(blue, (0., .186, .353), (.738, .073, .058))
    rod(model, blue, (-.343, .112, .346), (.340, .333, .346), .018, .018, 8)
    model.box(blue, (0., .347, 0.), (.870, .041, .868))
    model.box(steel, (0., .37875, 0.), (.789, .0225, .786))
    for x in (-.403, .403):
        model.box(blue, (x, .385, 0.), (.023, .080, .865))
    return model


def cure_cover(folder):
    model = Model("construction193-cure-cover", folder)
    canvas = coat(model, "Insulated stitched cover fabric", "canvas")
    edge = coat(model, "Bound cover edge and lift straps", "rubber")
    card = print_plate(model, "cover-label", .86)
    round_corners(model, canvas, (0., .091, 0.), (.696, .182, .702), .036)
    round_corners(model, canvas, (0., .178, .002), (.637, .045, .646), .036)
    for x in (-.230, .230):
        model.box(edge, (x, .198, 0.), (.038, .021, .634))
        front_card(model, card, x, .104, -.354, .158, .061)
        rod(model, edge, (x, .103, -.349), (x, .141, -.359), .015, .011, 8)
    return model


def signboard(folder, suffix, title, color):
    model = Model(f"construction193-{suffix}", folder)
    paint = coat(model, "Baked enamel sign backing", color)
    mark = print_plate(model, title)
    model.box(paint, (0., .187, -.024), (1.79, .374, .048))
    front_card(model, mark, 0., .188, -.051, 1.74, .336)
    steel = coat(model, "Fastened sign edge", "steel")
    for x in (-.856, .856):
        for y in (.047, .326):
            axle(model, steel, (x, y, -.046), 2, .014, .012, 8)
    return model


def sign(folder):
    return signboard(folder, "sign", "site-recovery", "oxide")


def precast_sign(folder):
    return signboard(folder, "precast-sign", "site-precast", "ocean")


def metadata(doc, name):
    hero = name in ("construction193-crusher", "construction193-mixer")
    extras = {"metersPerUnit": 1, "publicFacing": "+X" if hero else "-Z"}
    if hero:
        extras.update(statusLampM=LAMP, modelOffsetFromMachineAnchorM=[0., 0., -.5])
    if name == "construction193-kerbs":
        extras["pairedKerbSpacingOffsetsM"] = KERB_OFFSETS
    doc["asset"].update(generator="Survival Lab Prairie Construction fixtures", extras=extras)


def verify_placements(report):
    placements = [
        (BIN_SUPPORT, BIN_CONTACT, "rubble"), (BIN_SUPPORT, BIN_CONTACT, "graded"),
        (BIN_SUPPORT, BIN_CONTACT, "fines"),
        (CURE_SUPPORT, CURE_CONTACT, "cure-cover"),
        *((CURE_SUPPORT, (x, CURE_CONTACT[1], CURE_CONTACT[2]), "kerbs") for x in KERB_OFFSETS),
    ]
    for support, contact, item in placements:
        entry = report[f"construction193-{item}.glb"]
        low, high = entry["bounds_min_m"], entry["bounds_max_m"]
        cx, y, cz, w, d, clearance = support
        x, bottom, z = contact
        assert low[1] == 0 and high[1] < clearance and bottom == y
        assert cx - w / 2 <= x + low[0] <= x + high[0] <= cx + w / 2
        assert cz - d / 2 <= z + low[2] <= z + high[2] <= cz + d / 2
        entry.setdefault("contact_placements_m", []).append(contact)
    kerbs_bounds = report["construction193-kerbs.glb"]
    assert kerbs_bounds["bounds_min_m"][1] == 0.
    # Every curb crosses all four supporting planks, while the fork openings remain clear.
    pmin, pmax = kerbs_bounds["bounds_min_m"], kerbs_bounds["bounds_max_m"]
    assert KERB_OFFSETS[0] + pmax[0] < KERB_OFFSETS[1] + pmin[0]
    for offset in KERB_OFFSETS:
        for x, _, z, w, d, _ in PALLET_SUPPORTS:
            assert x - w / 2 < offset + pmin[0] and offset + pmax[0] < x + w / 2
            assert pmin[2] < z - d / 2 < z + d / 2 < pmax[2]
        kerbs_bounds["contact_placements_m"].append((offset, PALLET_CONTACT[1], PALLET_CONTACT[2]))
    for hero in ("crusher", "mixer"):
        report[f"construction193-{hero}.glb"]["status_lamp_m"] = LAMP


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    report = {}
    with TemporaryDirectory(prefix="construction193-") as temp:
        folder = Path(temp)
        textures(folder)
        for builder, limits, supports in [
            (crusher, (1.429, 1.82, .939), ()), (mixer, (1.429, 1.66, .939), ()),
            (floor_bin, (.47, .60, .47), (BIN_SUPPORT,)), (rubble, (.36, .40, .34), ()),
            (graded, (.36, .33, .34), ()), (fines, (.36, .23, .34), ()),
            (binder, (.47, .50, .47), ()), (pallet, (.47, .145, .47), PALLET_SUPPORTS),
            (kerbs, (.365, .29, .35), ()), (cure_rack, (.47, .46, .47), (CURE_SUPPORT,)),
            (cure_cover, (.38, .22, .38), ()), (sign, (.895, .374, .055), ()),
            (precast_sign, (.895, .374, .055), ()),
        ]:
            model = builder(folder)
            path = args.output / f"{model.name}.glb"
            model.write(args.output, configure_scene=lambda doc: metadata(doc, model.name))
            report[path.name] = verify(path, limits, supports)
    verify_placements(report)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
