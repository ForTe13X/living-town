"""Build the shared original finish catalog for domestic landing display bays.

All mounts face +Z into the room, with the finished wall at Z=0. A print is
scaled only in width/height. The shelf's width/depth are normalized to 1,
while its top is Y=0. Slot objects sit on Y=0 at their signed centers.
Requires Pillow. Run with --output to bake to a separate directory.
"""
from argparse import ArgumentParser
from collections import defaultdict
from math import cos, pi, radians, sin
from pathlib import Path
from random import Random
from struct import unpack_from
from tempfile import TemporaryDirectory
import json

from PIL import Image, ImageDraw

from build_court_props import ROOT
from build_bedroom136_accents import TexturedCatalog
from build_living128_decor import book, substrate
from build_parlor_seating import circle_part


NAME = "landing213-bay"
SCHOOLS = ("Arts and Crafts", "Art Deco", "Bauhaus")
# Each finish relates the joinery, metalwork, cloth bindings and glazed pots.
FINISHES = (
    (("A8774A", "68442E", "A1805B", "9C5340", "547D6A"),
     ("946C48", "463125", "B69B6E", "667D86", "A66E4D")),
    (("765747", "4F3B32", "C69C60", "376A70", "C29970"),
     ("865446", "583526", "C5A47E", "824A4A", "4E7873")),
    (("ABA397", "4E5254", "9CA7AA", "B2543F", "3C6C82"),
     ("BEA98A", "555D59", "B7B6AA", "BB852E", "778B60")),
)
PRINT_INKS = (
    (("E6C789", "D7AB75", "B97654", "779889", "426D66", "2D514D"),
     ("E3D6A3", "A2B69A", "717D89", "5B8583", "375E67", "364D52")),
    (("EDD3A3", "E2B982", "AB7951", "466E70", "2E5360", "1E3B4A"),
     ("ECD7B2", "CA947B", "A76362", "466B65", "713F4B", "4F303A")),
    (("EFE3C9", "E3B855", "A94E3E", "588197", "4E6965", "2F3B46"),
     ("EBDEBA", "BB9650", "B95648", "66816A", "4A747A", "333F40")),
)


def rgb(h):
    def linear(value):
        value /= 255
        return value / 12.92 if value <= 0.04045 else ((value + .055) / 1.055) ** 2.4
    return tuple(linear(int(h[i:i + 2], 16)) for i in (0, 2, 4))


def draw_print(folder, school, tone):
    width, height = 320, 270
    inks = tuple("#" + ink for ink in PRINT_INKS[school][tone])
    paper, pale, warm, cool, dark, deepest = inks
    image = Image.new("RGB", (width, height), paper)
    d = ImageDraw.Draw(image)
    rng = Random(21331 + school * 101 + tone * 973)
    if school == 0:
        sun_x = 224 if tone == 0 else 78
        d.ellipse((sun_x - 34, 29, sun_x + 34, 97), fill=pale, outline=warm, width=2)
        for i, ink in enumerate((cool, dark, deepest)):
            ridge = [(x, round(113 + i * 34 + 14 * sin(x / 31 + i + tone)
                               + 14 * sin(x / 61 - i))) for x in range(0, width + 3, 3)]
            d.polygon([*ridge, (width, height), (0, height)], fill=ink)
        d.polygon([(0, 216), (104, 200), (150, 203), (219, 188), (281, 192),
                   (320, 186), (320, 197), (281, 202), (220, 200), (154, 217),
                   (110, 213), (0, 229)], fill=cool)
        for x in (20, 37, 58, 72, 258, 285, 307):
            y = rng.randint(181, 220)
            d.line(((x - 6, 269), (x, y + 27), (x + 5, y)), fill=pale, width=2)
            for delta in (8, 17, 28):
                d.ellipse((x - delta // 3, y + delta, x + 3, y + delta + 5),
                          fill=warm if x > width // 2 else pale)
    elif school == 1:
        focus = (160 if tone == 0 else 117, 200)
        for angle in range(195, 352, 14):
            tip = lambda a: (focus[0] + 355 * cos(radians(a)), focus[1] + 355 * sin(radians(a)))
            d.polygon([focus, tip(angle), tip(angle + 6)], fill=pale)
        xr, yr = focus
        d.ellipse((xr - 43, yr - 172, xr + 43, yr - 86), fill=warm, outline=deepest, width=3)
        for i in range(9):
            x = 9 + i * 36
            y = 169 - (4 - abs(4 - i)) * 14 + rng.randint(-7, 15)
            ink = (cool, dark, deepest)[i % 3]
            d.rectangle((x, y + 18, x + 26, 271), fill=ink)
            d.rectangle((x + 4, y + 7, x + 22, y + 20), fill=ink)
            d.rectangle((x + 10, y, x + 17, y + 8), fill=ink)
            for j in range(3):
                d.line((x + 6 + 7 * j, y + 28, x + 6 + 7 * j, 255), fill=pale, width=2)
        d.rectangle((0, 257, width, height), fill=deepest)
    else:
        d.polygon([(24, 212), (297, 83), (297, 109), (24, 238)], fill=deepest)
        d.pieslice((27, 38, 204, 215), 180, 360, fill=warm)
        d.pieslice((27, 38, 204, 215), 0, 180, fill=cool)
        d.ellipse((175, 83, 261, 169), fill=paper, outline=deepest, width=5)
        d.rectangle((174, 143, 252, 227), fill=pale)
        d.polygon([(241, 190), (288, 137), (288, 226), (265, 242)], fill=dark)
        for y in (20, 29, 38):
            d.line((218, y, 294, y), fill=deepest, width=3)

    # The grain is printed into the pigment. A low amplitude lets the large
    # contours remain legible after the halftone has disappeared into mips.
    pixels = image.load()
    for y in range(height):
        for x in range(width):
            texel = rng.randint(-5, 5) + int(2 * cos(y * .87 + .7 * sin(x * .12)))
            pixels[x, y] = tuple(min(255, max(0, c + texel)) for c in pixels[x, y])
    image.save(folder / f"landing-print-{school}-{tone}.jpg", quality=89, subsampling=0)


def maps(folder):
    for school, name in enumerate(("quarter-oak", "walnut", "light-ash")):
        def grain(x, y):
            flow = sin(.029 * x + .037 * y) + .48 * sin(.071 * x - .025 * y)
            ribbon = sin(.29 * y + 2.3 * flow)
            pore = max(0., sin(y * 1.96 + flow) - .71)
            return 11 * ribbon - 20 * pore + 5 * cos(.63 * y + .37 * flow)
        substrate((256, 96), (221, 205, 181) if school == 1 else (224, 216, 201),
                  21342 + school, grain).save(folder / f"landing-{name}.jpg",
                                             quality=90, subsampling=0)
        for tone in range(2):
            draw_print(folder, school, tone)


def palette(m, school, tone):
    wood, edge, metal, accent, glaze = FINISHES[school][tone]
    timber = ["quarter-oak", "walnut", "light-ash"][school]
    return dict(
        wood=m.material("Oiled timber", rgb(wood), .53, base=f"landing-{timber}.jpg"),
        dark=m.material("Waxed nosing and brackets", rgb(edge), .49),
        metal=m.material("Fastenings", rgb(metal), .35, .46),
        cloth=m.material("Woven bindings", rgb(accent), .86),
        glaze=m.material("Fired glazed body", rgb(glaze), .34),
        clay=m.material("Exposed pottery body", rgb("D2B38B" if school == 0 else "C4B9A1"), .83),
        paper=m.material("Laid paper", rgb("DBCCA9"), .94),
        leaf=m.material("Leaf upper face", rgb("719359" if tone == 0 else "78A584"), .78),
        soil=m.material("Mineral grit", rgb("665744"), .94),
    )


def frame(m, p, school, tone):
    # A double bevel and bevelled mat keep an edge visible at standard zoom.
    m.box(p["dark"], (0, 0, .020), (1., 1., .040))
    for inset, width, depth, mat in [(.044, .041, .022, p["wood"]),
                                     (.085, .023, .029, p["metal"])]:
        end = 1. - 2 * inset
        for sign in (-1, 1):
            m.box(mat, (sign * (.5 - inset), 0., .038), (width, end + width, depth))
            m.box(mat, (0., sign * (.5 - inset), .038), (end - width, width, depth))
    m.box(p["paper"], (0., 0., .041), (.805, .805, .005))
    img = m.material("Original landing print", (1., 1., 1.), .97,
                     base=f"landing-print-{school}-{tone}.jpg")
    x, y, z = .361, .349, .045
    m.quad(img, [(-x, -y, z), (x, -y, z), (x, y, z), (-x, y, z)])


def sconce(m, p, school, tone):
    opal = m.material("Warm opal diffuser", rgb("F8E4BB" if school == 0 else "FFF0D7"), .49)
    m.materials[opal]["emissiveFactor"] = [0.38, 0.27, 0.14] if tone == 0 else [0.34, 0.28, 0.21]
    if school == 0:
        # Pegged oak back, bronze cage and a roughly bell-shaped diffuser.
        m.box(p["wood"], (0, 0, .015), (.146, .226, .030))
        for x in (-.066, .066):
            m.box(p["metal"], (x, -.014, .063), (.014, .143, .084))
        circle_part(m, opal, (0, 0, .074), [
            (-.070, .055, .036), (-.042, .065, .043),
            (.038, .035, .034), (.064, .028, .024)], 12)
        m.box(p["dark"], (0, -.077, .063), (.151, .013, .113))
        m.box(p["metal"], (0, .072, .071), (.089, .015, .073))
    elif school == 1:
        # Stepped brass roots support a fluted fan under a single opal face.
        for x, y, w, h in [(.0, -.030, .160, .171), (.0, -.001, .192, .120)]:
            m.box(p["metal"], (x, y, .020), (w, h, .040))
        for i in range(-3, 4):
            height = .198 - abs(i) * .032
            m.box(opal, (i * .023, .013, .070), (.025, height, .071))
        m.box(p["dark"], (0, -.058, .075), (.194, .016, .081))
        m.box(p["metal"], (0, -.068, .065), (.167, .014, .087))
    else:
        # Cylindrical opal tube below a folded enamel canopy.
        m.box(p["dark"], (0, 0, .017), (.127, .199, .034))
        circle_part(m, opal, (0, 0, .072), [
            (-.083, .038, .038), (-.077, .045, .042), (.076, .045, .042),
            (.083, .038, .038)], 14)
        for y in (-.082, .083):
            circle_part(m, p["metal"], (0, 0, .072), [
                (y - .012, .047, .044), (y + .012, .047, .044)], 14)
        m.box(p["cloth"], (0, .090, .064), (.183, .022, .117))


def ledge(m, p, school, _tone):
    thickness = (.045, .040, .037)[school]
    m.box(p["wood"], (0, -thickness * .5, .485), (.988, thickness, .970))
    m.box(p["dark"], (0, -thickness * .53, .965), (.995, thickness * .57, .069))
    m.box(p["wood"], (0, .037, .027), (.989, .074, .054))
    for x in (-.322, .322):
        m.box(p["dark"], (x, -.099, .034), (.056, .166, .068))
        m.box(p["metal"], (x, -.111, .072), (.023, .025, .009))
        for i in range(4):
            depth = .66 - i * .142
            m.box(p["wood"], (x, -.044 - i * .023, depth * .5),
                  (.071 + i * .010, .023, depth))


def ceramics(m, p, school, tone):
    # Rounded shoulder, defined rim, and contrasting exposed foot.
    height = (.118, .109, .128)[school] - tone * .012
    wide = (.030, .028, .025)[school]
    x, z = -.021, -.011
    circle_part(m, p["clay"], (x, 0, z), [(0, wide * .68, wide * .68),
                                          (.012, wide * .80, wide * .80)], 14)
    circle_part(m, p["glaze"], (x, 0, z), [
        (.011, wide * .80, wide * .80), (height * .37, wide, wide * .96),
        (height * .67, wide * .91, wide * .88), (height * .90, wide * .61, wide * .60),
        (height, wide * .63, wide * .61), (height, wide * .52, wide * .51),
        (height * .80, wide * .47, wide * .46), (height * .39, .003, .003)], 16)
    circle_part(m, p["clay"], (.030, 0, .016), [
        (0, .013, .014), (.010, .018, .020), (.034, .029, .027),
        (.039, .029, .027), (.039, .024, .021), (.015, .014, .014),
        (.011, .002, .002)], 14)


def books(m, p, _school, tone):
    if tone == 0:
        for x, width, height, mat in [
            (-.067, .036, .134, p["cloth"]), (-.027, .040, .116, p["dark"]),
            (.021, .050, .147, p["glaze"]), (.072, .037, .129, p["cloth"]),
        ]:
            book(m, mat, p["paper"], x, 0., .002, width, height, .086, upright=True)
            m.box(p["metal"], (x, height * .62, .047), (width * .67, .014, .003))
    else:
        for x, y, width, height, depth, mat in [
            (0., 0., .193, .026, .090, p["dark"]), (.014, .026, .160, .028, .086, p["cloth"]),
            (-.013, .054, .149, .031, .075, p["glaze"]),
        ]:
            book(m, mat, p["paper"], x, y, 0., width, height, depth)


def plant(m, p, school, tone):
    circle_part(m, p["glaze"], (0, 0, 0), [
        (0., .031, .028), (.008, .035, .031), (.066, .045, .043),
        (.069, .046, .043), (.070, .039, .037), (.054, .035, .032)], 14)
    circle_part(m, p["soil"], (0, 0, 0), [(.055, .002, .002), (.059, .039, .036)], 14)
    for index in range(7):
        angle = (index * 2.4 + school) % (2 * pi)
        height = .090 + (index % 4) * .018 + tone * .006
        spread = .035 + (index % 3) * .013
        dx, dz = cos(angle), sin(angle)
        at = lambda base, y, width: (dx * base - dz * width, y, dz * base + dx * width)
        low, tip = at(.003, .061, 0), at(spread, height + .021, 0)
        waist = .017 + .003 * tone
        left = at(spread * .63, height, -waist)
        right = at(spread * .63, height + .004, waist)
        m.quad(p["leaf"], [low, right, tip, left])
        m.quad(p["leaf"], [left, tip, right, low])


FAMILIES = (
    ("Print", frame), ("Sconce", sconce), ("Ledge", ledge),
    ("Ceramics", ceramics), ("Books", books), ("Small plant", plant),
)


def build(folder):
    maps(folder)
    model = TexturedCatalog(NAME, folder)
    group_ids = []
    for label, make in FAMILIES:
        for school, name in enumerate(SCHOOLS):
            for tone in range(2):
                start = len(model.materials)
                make(model, palette(model, school, tone), school, tone)
                scene = f"{label} / {name} / tone {tone + 1}"
                group_ids.append((scene, set(range(start, len(model.materials)))))
    return model, group_ids


def save(model, groups, output):
    def catalog(doc):
        doc["asset"]["generator"] = "Survival Lab original landing furnishings"
        primitives = doc["meshes"][0]["primitives"]
        doc["meshes"], doc["nodes"], doc["scenes"] = [], [], []
        for scene, materials in groups:
            group = [p for p in primitives if p["material"] in materials]
            index = len(doc["scenes"])
            doc["meshes"].append({"name": scene, "primitives": group})
            doc["nodes"].append({"name": scene, "mesh": index})
            doc["scenes"].append({"name": scene, "nodes": [index]})
    model.write(output, configure_scene=catalog)


def inspect(path):
    data = path.read_bytes()
    _, version, size, json_size, kind = unpack_from("<4sIII4s", data)
    assert version == 2 and size == len(data) and kind == b"JSON"
    doc = json.loads(data[20:20 + json_size])
    assert len(doc["scenes"]) == len(FAMILIES) * len(SCHOOLS) * 2
    counts = defaultdict(list)
    for scene, mesh in zip(doc["scenes"], doc["meshes"], strict=True):
        family = scene["name"].split(" / ")[0]
        counts[family].append(sum(doc["accessors"][p["indices"]]["count"] // 3
                                  for p in mesh["primitives"]))
        positions = [doc["accessors"][p["attributes"]["POSITION"]]
                     for p in mesh["primitives"]]
        minimum = [min(p["min"][i] for p in positions) for i in range(3)]
        maximum = [max(p["max"][i] for p in positions) for i in range(3)]
        if family == "Sconce":
            assert minimum[2] >= 0 and maximum[2] < .129
            assert max(abs(minimum[0]), maximum[0]) < .101
            assert max(abs(minimum[1]), maximum[1]) < .123
        if family == "Ledge":
            assert minimum[2] >= 0 and maximum[2] <= 1
            assert max(abs(minimum[0]), maximum[0]) <= .5
        limits = {"Books": (.112, .051), "Ceramics": (.067, .058), "Small plant": (.086, .063)}
        if family in limits:
            half_x, half_z = limits[family]
            assert max(abs(minimum[0]), maximum[0]) <= half_x
            assert max(abs(minimum[2]), maximum[2]) <= half_z
            assert abs(minimum[1]) < .00001
    print(f"{path.name}  {len(data):,} bytes  {len(doc['scenes'])} scenes")
    print(", ".join(f"{family}: ≤{max(amount)} triangles" for family, amount in counts.items()))


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="landing213-") as scratch:
        model, groups = build(Path(scratch))
        save(model, groups, args.output)
    inspect(args.output / f"{NAME}.glb")


if __name__ == "__main__":
    main()
