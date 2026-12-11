"""Build and audit the two-deck sales fixtures used by the retail program."""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import cos, hypot, sin, tau
from pathlib import Path
from random import Random
from struct import iter_unpack, unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT


DECK_Y = (0.420, 0.960)
WIDTH = 0.640
DEPTH = 0.380
HALF_WIDTH = WIDTH / 2
HALF_DEPTH = DEPTH / 2
MAX_WIDTH = 0.840
MAX_DEPTH = 0.570
TEXELS = 128
EPSILON = 0.00002


def surface_maps(folder, name, tone, roughness, weave=False):
    rng = Random(154292 + sum(ord(letter) for letter in name))
    grain = []
    for y in range(TEXELS):
        for x in range(TEXELS):
            if weave:
                relief = 0.55 * cos(tau * x / 4) + 0.40 * cos(tau * y / 5)
                relief += 0.20 * cos(tau * (x + y) / 31)
            else:
                curve = 1.1 * sin(tau * x / TEXELS) + 0.43 * cos(tau * x / 54)
                relief = 0.50 * cos(tau * (y + curve) / 12)
                relief += 0.26 * sin(tau * (y + curve) / 3.7)
                relief += 0.30 * sin(tau * (y + x * 0.018) / 31)
            grain.append(relief + rng.uniform(-0.22, 0.22))

    def clamp(value):
        return max(0, min(255, round(value)))

    def texel(x, y):
        return grain[(y % TEXELS) * TEXELS + x % TEXELS]

    color = Image.new("RGB", (TEXELS, TEXELS))
    color.putdata([tuple(clamp(channel * (1 + relief * 0.095)) for channel in tone) for relief in grain])
    color.save(folder / f"{name}-color.png")

    packed = Image.new("RGB", (TEXELS, TEXELS))
    packed.putdata([(255, clamp(roughness - 13 * relief), 0) for relief in grain])
    packed.save(folder / f"{name}-arm.png")

    normals = []
    for y in range(TEXELS):
        for x in range(TEXELS):
            dx = (texel(x - 1, y) - texel(x + 1, y)) * 0.18
            dy = (texel(x, y + 1) - texel(x, y - 1)) * 0.18
            length = hypot(dx, dy, 1)
            normals.append(tuple(clamp(127.5 * (1 + v / length)) for v in (dx, dy, 1)))
    normal = Image.new("RGB", (TEXELS, TEXELS))
    normal.putdata(normals)
    normal.save(folder / f"{name}-normal.png")


def finish(model, name, texture):
    return model.material(
        name, (1, 1, 1), 1.0,
        base=f"{texture}-color.png",
        arm=f"{texture}-arm.png",
        normal=f"{texture}-normal.png",
    )


def label(model, folder, name, text, ink, stock):
    card = Image.new("RGB", (256, 56), stock)
    draw = ImageDraw.Draw(card)
    draw.rectangle((3, 3, 252, 52), outline=ink, width=2)
    draw.text((128, 28), text, anchor="mm", font=ImageFont.load_default(size=29), fill=ink)
    filename = f"{name}-print.png"
    card.save(folder / filename)
    return model.material(name, (1, 1, 1), 0.87, base=filename)


def front_card(model, material, x, y, z, width, height):
    left, right = x - width / 2, x + width / 2
    bottom, top = y - height / 2, y + height / 2
    model.quad(material, [(right, bottom, z), (left, bottom, z), (left, top, z), (right, top, z)])


def deck(model, timber, edge, y):
    # This board's top is the exact load plane. The remaining frame sits outside it.
    thickness = 0.034
    model.box(timber, (0, y - thickness / 2, 0), (WIDTH, thickness, DEPTH))
    for x in (-0.353, 0.353):
        model.box(edge, (x, y - thickness / 2, 0), (0.066, thickness, DEPTH))
    for z in (-0.225, 0.225):
        model.box(edge, (0, y - thickness / 2, z), (0.772, thickness, 0.070))


def footing(model, legs, shoe, x, z, height, size):
    model.box(shoe, (x, 0.011, z), (size + 0.010, 0.022, size + 0.010))
    model.box(legs, (x, (height + 0.022) / 2, z), (size, height - 0.022, size))


def produce(folder):
    model = Model("retail154-sales-produce", folder)
    pine = finish(model, "Waxed pale pine", "pine")
    green = model.material("Cultivated green painted rack", (0.080, 0.295, 0.137), 0.68)
    dark = model.material("Forest green scuff shoes", (0.030, 0.105, 0.058), 0.84)
    fresh = label(model, folder, "Grocer enamel header", "FRESH", (230, 235, 196), (43, 93, 58))

    for side in (-1, 1):
        x = side * 0.371
        footing(model, green, dark, x, -0.229, 0.945, 0.049)
        footing(model, green, dark, x, 0.232, 1.194, 0.049)
        for y in DECK_Y:
            model.box(pine, (x, y + 0.053, -0.021), (0.028, 0.022, 0.424))
            for z in (-0.158, -0.082, -0.006, 0.070, 0.146):
                model.box(green, (x, y + 0.016, z), (0.026, 0.066, 0.030))

    for y in DECK_Y:
        deck(model, pine, pine, y)
        model.box(green, (0, y - 0.094, -0.241), (0.736, 0.020, 0.030))
        model.box(green, (0, y - 0.041, -0.244), (0.736, 0.017, 0.032))
        for x in range(-6, 7):
            model.box(pine, (x * 0.052, y - 0.067, -0.242), (0.027, 0.048, 0.029))
        model.box(green, (0, y + 0.052, 0.229), (0.735, 0.022, 0.032))

    model.box(pine, (0, 1.146, 0.231), (0.732, 0.118, 0.033))
    model.box(green, (0, 1.146, 0.207), (0.705, 0.079, 0.018))
    front_card(model, fresh, 0, 1.148, 0.197, 0.234, 0.057)
    return model


def clothing(folder):
    model = Model("retail154-sales-clothing", folder)
    canvas = finish(model, "Woven slate cotton apron", "canvas")
    oak = finish(model, "Pale limed oak", "limed-oak")
    sage = model.material("Sage enamel frames", (0.226, 0.352, 0.284), 0.72)
    dark = model.material("Dark floor shoes", (0.050, 0.090, 0.081), 0.68)
    alloy = model.material("Dull anodized label clips", (0.38, 0.43, 0.39), 0.48, 0.38)
    size = label(model, folder, "Cotton size strip", "S     M     L", (235, 231, 207), (72, 92, 83))

    for x in (-0.361, 0.361):
        footing(model, sage, dark, x, -0.231, 0.956, 0.039)
        footing(model, sage, dark, x, 0.227, 1.144, 0.039)
        model.box(sage, (x, 0.138, 0), (0.036, 0.033, 0.443))
        model.box(canvas, (x, 0.676, 0.191), (0.031, 0.456, 0.044))
        model.box(oak, (x, 1.001, 0), (0.054, 0.028, 0.474))

    for y in DECK_Y:
        deck(model, oak, oak, y)
        model.box(canvas, (0, y - 0.064, -0.240), (0.705, 0.065, 0.040))
        model.box(sage, (0, y - 0.098, -0.238), (0.705, 0.015, 0.045))
        model.box(alloy, (0, y - 0.058, -0.265), (0.404, 0.048, 0.010))
        front_card(model, size, 0, y - 0.057, -0.271, 0.385, 0.036)
        for x in (-0.315, 0.315):
            model.box(alloy, (x, y - 0.058, -0.266), (0.026, 0.024, 0.011))

    model.box(canvas, (0, 1.093, 0.229), (0.704, 0.091, 0.032))
    model.box(oak, (0, 1.145, 0.229), (0.758, 0.024, 0.046))
    for x in (-0.233, 0, 0.233):
        model.box(alloy, (x, 1.089, 0.207), (0.041, 0.030, 0.009))
    return model


def price_rail(model, material, y):
    # Active face rises away from the customer at the front. Its back edge is
    # still 24 mm outside the first supported point in Z.
    a = (-0.351, y - 0.011, -0.269)
    b = (0.351, y - 0.011, -0.269)
    c = (0.351, y + 0.022, -0.214)
    d = (-0.351, y + 0.022, -0.214)
    e, f, g, h = [(x, y - 0.036, z) for x, _, z in (a, b, c, d)]
    for face in ((a, d, c, b), (e, f, g, h), (f, e, a, b),
                 (h, g, c, d), (e, h, d, a), (g, f, b, c)):
        model.quad(material, face)


def dry(folder):
    model = Model("retail154-sales-dry", folder)
    oak = finish(model, "Open-pore honey oak", "gold-oak")
    canvas = finish(model, "Dusty sage bookbinder cloth", "bookcloth")
    trim = model.material("Mature oak edge", (0.248, 0.153, 0.087), 0.72)
    shoes = model.material("Dark timber kick", (0.088, 0.069, 0.054), 0.81)
    bronze = model.material("Patinated bronze corner clips", (0.32, 0.236, 0.139), 0.55, 0.37)
    print_face = label(model, folder, "Paper books category card", "BOOKS", (86, 64, 43), (216, 197, 159))

    for x in (-0.368, 0.368):
        model.box(shoes, (x, 0.030, 0), (0.073, 0.060, 0.511))
        model.box(oak, (x, 0.513, 0.022), (0.063, 0.906, 0.432))
        model.box(trim, (x, 0.974, 0.022), (0.071, 0.028, 0.438))
        model.box(oak, (x, 1.024, 0.196), (0.063, 0.092, 0.113))
        for y in DECK_Y:
            model.box(bronze, (x, y - 0.072, -0.205), (0.040, 0.044, 0.009))

    model.box(oak, (0, 0.065, 0.192), (0.724, 0.052, 0.084))
    model.box(canvas, (0, 0.525, 0.235), (0.730, 0.902, 0.025))
    for y in DECK_Y:
        deck(model, oak, trim, y)
        model.box(trim, (0, y - 0.049, -0.232), (0.711, 0.048, 0.069))
        price_rail(model, oak, y)
        model.box(bronze, (0, y - 0.052, -0.269), (0.212, 0.037, 0.008))
        front_card(model, print_face, 0, y - 0.051, -0.274, 0.194, 0.027)
    model.box(oak, (0, 1.046, 0.228), (0.754, 0.047, 0.069))
    return model


def stream(doc, payload, index, format_):
    row = doc["accessors"][index]
    view = doc["bufferViews"][row["bufferView"]]
    offset = view.get("byteOffset", 0) + row.get("byteOffset", 0)
    return list(iter_unpack(format_, payload[offset:offset + view["byteLength"]]))


def clip(poly, axis, lower, upper):
    for bound, direction in ((lower, 1), (upper, -1)):
        if not poly:
            break
        output = []
        for start, end in zip(poly[-1:] + poly[:-1], poly):
            first = (start[axis] - bound) * direction
            second = (end[axis] - bound) * direction
            if (first >= 0) != (second >= 0):
                ratio = first / (first - second)
                output.append(tuple(a + (b - a) * ratio for a, b in zip(start, end, strict=True)))
            if second >= 0:
                output.append(end)
        poly = output
    return poly


def region(poly, width, depth):
    return clip(clip(poly, 0, -width, width), 2, -depth, depth)


def horizontal_area(poly):
    return sum(a[2] * b[0] - a[0] * b[2] for a, b in zip(poly, poly[1:] + poly[:1])) / 2


def audit(path):
    data = path.read_bytes()
    assert unpack_from("<4sII", data) == (b"glTF", 2, len(data))
    json_size, tag = unpack_from("<I4s", data, 12)
    assert tag == b"JSON"
    doc = json.loads(data[20:20 + json_size])
    meshes = doc["meshes"]
    assert len(meshes) == 1 and set(doc["nodes"][0]) == {"mesh", "name"}
    payload = data[28 + json_size:]
    faces = []
    vertices = []
    for primitive in meshes[0]["primitives"]:
        positions = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
        indices = [i for (i,) in stream(doc, payload, primitive["indices"], "<H")]
        vertices += positions
        faces.extend([positions[i] for i in indices[n:n + 3]] for n in range(0, len(indices), 3))

    xyz = tuple(zip(*vertices))
    minimum = [min(axis) for axis in xyz]
    maximum = [max(axis) for axis in xyz]
    assert abs(minimum[1]) < EPSILON
    assert max(abs(minimum[0]), abs(maximum[0])) <= MAX_WIDTH / 2 + EPSILON
    assert max(abs(minimum[2]), abs(maximum[2])) <= MAX_DEPTH / 2 + EPSILON
    assert len(faces) < 2000
    deck_areas = {}
    for height in DECK_Y:
        area = sum(horizontal_area(region(face, HALF_WIDTH, HALF_DEPTH))
                   for face in faces if all(abs(p[1] - height) < EPSILON for p in face))
        assert abs(area - WIDTH * DEPTH) < EPSILON, (path.name, height, area)
        # Finite clearance also rejects vertical plates crossing the usable area.
        for face in faces:
            inside = region(face, HALF_WIDTH - EPSILON, HALF_DEPTH - EPSILON)
            assert not clip(inside, 1, height + EPSILON, height + 0.28), (path.name, height, face)
        deck_areas[str(height)] = round(area, 6)
    assert all("uri" not in image for image in doc["images"])
    return {
        "triangles": len(faces), "bounds_min": [round(x, 6) for x in minimum],
        "bounds_max": [round(x, 6) for x in maximum],
        "central_deck_area_m2_by_height": deck_areas,
        "clearance_m_above_each_deck": 0.28, "embedded_images": len(doc["images"]),
        "bytes": len(data), "sha256": sha256(data).hexdigest(),
    }


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path, help="Optional mesh and hash receipt JSON.")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    result = {}
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        surface_maps(folder, "pine", (182, 144, 91), 182)
        surface_maps(folder, "limed-oak", (173, 150, 114), 197)
        surface_maps(folder, "canvas", (87, 112, 104), 223, weave=True)
        surface_maps(folder, "gold-oak", (151, 116, 80), 187)
        surface_maps(folder, "bookcloth", (93, 104, 79), 227, weave=True)
        for builder in (produce, clothing, dry):
            model = builder(folder)
            model.write(args.output)
            file = args.output / f"{model.name}.glb"
            result[file.name] = audit(file)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
