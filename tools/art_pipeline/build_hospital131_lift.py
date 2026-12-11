"""Build an original two-wide hospital lift at the centre of its docking threshold.

Local -Z faces the landing. The cab's five independent scenes share the mounting
frame, and the optional ceiling is kept separate so cutaways can show passengers.
"""

from argparse import ArgumentParser
from math import cos, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_living128_decor import substrate


APERTURE = .740
HEAD = 2.180
SILL_BACK = .105
CAR_EDGE = .970
CAR_REAR = 2.970


def steel_maps(folder):
    width, height = 256, 256
    rng = Random(530131)
    strokes = [rng.uniform(-1, 1) for _ in range(width)]
    diffuse, orm, relief = [], [], []
    for y in range(height):
        row = []
        for x in range(width):
            brush = strokes[x] * .66 + .31 * sin(x * .92 + .08 * cos(y / 31))
            patina = .64 * sin(x / 40 + y / 64) + .25 * cos(y / 18 - x / 24)
            wear = min(0, rng.uniform(-1.05, 1))
            shade = 10 * brush + 6 * patina + 4 * wear
            diffuse.append(tuple(round(level + shade) for level in (171, 181, 177)))
            orm.append((250, round(111 + 14 * brush + 9 * patina), 166))
            row.append(.20 + .016 * brush + .012 * patina + .003 * wear)
        relief.append(row)
    normal = []
    for y in range(height):
        for x in range(width):
            dx = relief[y][(x - 1) % width] - relief[y][(x + 1) % width]
            dy = relief[(y + 1) % height][x] - relief[(y - 1) % height][x]
            n = sqrt(dx * dx + dy * dy + 1)
            normal.append(tuple(round(127.5 + 127.5 * k / n) for k in (dx, dy, 1)))
    for channel, pixels in [("diffuse", diffuse), ("orm", orm), ("normal", normal)]:
        image = Image.new("RGB", (width, height))
        image.putdata(pixels)
        image.save(folder / f"steel-{channel}.png", optimize=True)


def finish_maps(folder):
    steel_maps(folder)
    for name, tone, seed in [
        ("powder", (69, 105, 102), 209),
        ("laminate", (154, 172, 160), 612),
    ]:
        image = substrate((208, 160), tone, seed,
                          lambda x, y: 2.2 * sin(x / 22 + y / 14) + 1.2 * cos(y * 2.34))
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)
    vinyl = substrate((320, 320), (105, 126, 120), 391,
                      lambda x, y: 2.5 * sin(x / 52 + cos(y / 36)))
    draw = ImageDraw.Draw(vinyl)
    rng = Random(1317)
    chips = [(133, 148, 131), (83, 108, 102), (159, 155, 122), (75, 106, 113)]
    for _ in range(1450):
        x, y = rng.randrange(320), rng.randrange(320)
        dx, dy = rng.randrange(1, 4), rng.randrange(1, 3)
        draw.polygon([(x, y), (x + dx, y + 1), (x, y + dy)], fill=rng.choice(chips))
    vinyl.save(folder / "vinyl.jpg", quality=94, subsampling=0)

    sign = Image.new("RGB", (330, 92), (34, 65, 63))
    draw = ImageDraw.Draw(sign)
    draw.rectangle((3, 4, 326, 87), outline=(123, 153, 132), width=3)
    draw.text((170, 45), "LIFT", anchor="mm", fill=(240, 228, 187),
              font=ImageFont.load_default(size=67), stroke_width=1)
    for x, direction in [(46, -1), (289, 1)]:
        draw.polygon([(x, 43 + direction * 14), (x - 12, 43), (x + 12, 43)],
                     fill=(202, 166, 98))
    sign.save(folder / "lift-label.png", optimize=True)


def materials(model, roles):
    data = {
        "steel": ("Vertical brushed stainless", (1, 1, 1), 1, 1, "steel-diffuse.png",
                  "steel-normal.png", "steel-orm.png"),
        "powder": ("Sage powder coated steel", (1, 1, 1), .62, .16, "powder.jpg"),
        "laminate": ("Cleanable mineral laminate", (1, 1, 1), .57, 0, "laminate.jpg"),
        "vinyl": ("Resilient speckled safety vinyl", (1, 1, 1), .71, 0, "vinyl.jpg"),
        "trim": ("Deep blue-grey bumper", (.046, .083, .077), .76, .14),
        "dark": ("Graphite rubber gasket", (.034, .048, .049), .83),
        "bezel": ("Satin trim and fixings", (.51, .58, .53), .39, .52),
        "lamp": ("Frosted luminaire", (.86, .93, .77), .35),
        "print": ("Enamel lift wayfinding", (1, 1, 1), .55, 0, "lift-label.png"),
        "amber": ("Amber direction lens", (.74, .49, .17), .42),
    }
    selected = {role: model.material(*data[role]) for role in roles.split()}
    if "lamp" in selected:
        model.materials[selected["lamp"]]["emissiveFactor"] = [.22, .25, .16]
    return selected


def front(model, mat, x, y, z, width, height):
    model.quad(mat, [(x + width / 2, y - height / 2, z),
                     (x - width / 2, y - height / 2, z),
                     (x - width / 2, y + height / 2, z),
                     (x + width / 2, y + height / 2, z)])


def block(model, material, x, y, z):
    model.box(material, ((x[0] + x[1]) / 2, (y[0] + y[1]) / 2, (z[0] + z[1]) / 2),
              (x[1] - x[0], y[1] - y[0], z[1] - z[0]))


def landing(folder):
    model = Model("hospital131-lift-landing", folder)
    m = materials(model, "steel powder trim dark bezel lamp print amber")
    for sign in (-1, 1):
        x = tuple(sorted((sign * APERTURE, sign * .990)))
        block(model, m["powder"], x, (0, HEAD), (-.082, .013))
        jamb = tuple(sorted((sign * APERTURE, sign * .815)))
        block(model, m["steel"], jamb, (.006, HEAD), (-.092, .014))
        model.box(m["trim"], (sign * .923, .142, -.088), (.128, .278, .023))
        model.box(m["bezel"], (sign * .933, 2.064, -.084), (.095, .043, .022))
        for y in (.23, 2.04):
            rod(model, m["bezel"], (sign * .779, y, -.094),
                (sign * .779, y, -.099), .006, .006, 10)

    # Each slot is physically cut between the flush threshold bearing strips.
    for z in [(-.090, .019), (.031, .044), (.056, .069), (.081, SILL_BACK)]:
        block(model, m["steel"], (-APERTURE, APERTURE), (-.030, 0), z)
    for z in (.025, .050, .075):
        model.box(m["dark"], (0, -.011, z), (2 * APERTURE, .014, .012))

    block(model, m["powder"], (-.990, .990), (HEAD, 2.544), (-.086, .020))
    block(model, m["steel"], (-.810, .810), (HEAD, HEAD + .064), (-.096, .017))
    model.box(m["trim"], (0, 2.385, -.093), (.662, .217, .026))
    front(model, m["print"], 0, 2.385, -.108, .626, .181)

    x = .889
    model.box(m["steel"], (x, 1.236, -.092), (.139, .338, .019))
    model.box(m["dark"], (x, 1.236, -.105), (.093, .259, .010))
    for y in (1.178, 1.284):
        rod(model, m["bezel"], (x, y, -.111), (x, y, -.119), .027, .026, 16)
        rod(model, m["amber"], (x, y, -.120), (x, y, -.125), .018, .018, 16)
    for y, sign in [(1.178, -1), (1.284, 1)]:
        model.quad(m["lamp"], [(x + .010, y, -.126), (x - .010, y, -.126),
                               (x - .003, y + sign * .008, -.126),
                               (x + .003, y + sign * .008, -.126)]
                   [::1 if sign > 0 else -1])
    return model


def leaf(folder, left):
    model = Model(f"hospital131-lift-{'left' if left else 'right'}-leaf", folder)
    m = materials(model, "steel trim dark bezel")
    block(model, m["steel"], (-.126, .126), (.014, 2.177), (-.008, .009))
    x = .120 if left else -.120
    model.box(m["dark"], (x, 1.093, -.008), (.012, 2.146, .002))
    model.box(m["trim"], (0, .045, -.008), (.226, .046, .002))
    # A thin return at the running edge gives the nesting panels individual silhouettes.
    model.box(m["bezel"], (-x, 1.098, -.0084), (.012, 2.137, .0012))
    return model


def deck(model, m):
    block(model, m["dark"], (-CAR_EDGE, CAR_EDGE), (-.070, -.018), (SILL_BACK, CAR_REAR))
    block(model, m["vinyl"], (-.919, .919), (-.020, 0), (.157, 2.914))
    for left, right in [(-CAR_EDGE, -.919), (.919, CAR_EDGE)]:
        block(model, m["steel"], (left, right), (-.020, 0), (.157, 2.914))
    for z in [(SILL_BACK, .115), (.121, .134), (.140, .157), (2.914, CAR_REAR)]:
        block(model, m["steel"], (-CAR_EDGE, CAR_EDGE), (-.020, 0), z)
    for start, end in [(.115, .121), (.134, .140)]:
        block(model, m["trim"], (-CAR_EDGE, CAR_EDGE), (-.020, -.001), (start, end))


def side_wall(model, m, sign):
    x = tuple(sorted((sign * .920, sign * CAR_EDGE)))
    block(model, m["laminate"], x, (0, 2.291), (.107, 2.944))
    for z in (.114, 1.050, 1.990, 2.920):
        model.box(m["steel"], (sign * .918, 1.182, z), (.010, 2.205, .025))
    for y, h, material in [(.106, .196, m["steel"]), (.615, .135, m["trim"]),
                            (2.211, .207, m["steel"])]:
        model.box(material, (sign * .912, y, 1.525), (.031, h, 2.806))
    for z in (.904, 2.247):
        rod(model, m["bezel"], (sign * .915, .999, z),
            (sign * .850, .999, z), .019, .019, 12)
    rod(model, m["steel"], (sign * .850, .999, .843),
        (sign * .850, .999, 2.313), .022, .022, 16)
    if sign > 0:
        controls(model, m)


def controls(model, m):
    x, z = .899, .491
    model.box(m["steel"], (x, 1.296, z), (.040, .675, .417))
    model.box(m["trim"], (x - .028, 1.535, z), (.021, .109, .269))
    model.box(m["lamp"], (x - .041, 1.534, z), (.007, .065, .160))
    for y in (1.227, 1.317, 1.404):
        for along in (-.071, .071):
            rod(model, m["dark"], (x - .020, y, z + along),
                (x - .026, y, z + along), .027, .027, 16)
            rod(model, m["bezel"], (x - .025, y, z + along),
                (x - .035, y, z + along), .018, .018, 16)
    for along in (-.075, .075):
        model.box(m["trim"], (x - .025, 1.109, z + along), (.011, .033, .071))
    rod(model, m["amber"], (x - .018, 1.046, z),
        (x - .030, 1.046, z), .023, .023, 16)


def rear_wall(model, m):
    block(model, m["laminate"], (-CAR_EDGE, CAR_EDGE), (0, 2.291), (2.926, CAR_REAR))
    for x in (-.907, 0, .907):
        model.box(m["steel"], (x, 1.180, 2.924), (.020, 2.189, .012))
    for y, height, material in [(.105, .198, m["steel"]), (.615, .135, m["trim"]),
                                (2.209, .210, m["steel"])]:
        model.box(material, (0, y, 2.911), (1.851, height, .030))
    for x in (-.643, .643):
        rod(model, m["bezel"], (x, .999, 2.912), (x, .999, 2.846), .019, .019, 12)
    rod(model, m["steel"], (-.711, .999, 2.846), (.711, .999, 2.846), .022, .022, 16)
    model.box(m["trim"], (0, 1.943, 2.923), (.769, .144, .014))
    for y in (1.902, 1.931, 1.959, 1.986):
        model.box(m["bezel"], (0, y, 2.913), (.732, .008, .008))


def ceiling(model, m):
    block(model, m["powder"], (-CAR_EDGE, CAR_EDGE), (2.278, 2.354), (.111, CAR_REAR))
    for z in (.802, 2.241):
        model.box(m["bezel"], (0, 2.266, z), (1.522, .028, .317))
        model.box(m["lamp"], (0, 2.249, z), (1.416, .010, .239))
    model.box(m["trim"], (0, 2.265, 1.517), (.507, .023, .271))
    for z in (1.430, 1.470, 1.510, 1.550, 1.590):
        model.box(m["bezel"], (0, 2.252, z), (.466, .009, .010))


def car(folder, output):
    model = Model("hospital131-lift-cab", folder)
    palette = materials(model, "steel powder laminate vinyl trim dark bezel lamp amber")
    parts = [
        ("floor", deck),
        ("left", lambda model, m: side_wall(model, m, -1)),
        ("right", lambda model, m: side_wall(model, m, 1)),
        ("rear", rear_wall),
        ("ceiling", ceiling),
    ]
    material_groups = []
    for name, build in parts:
        # Give each spatial part its own primitive list while sharing packed texture bytes.
        offset = len(model.materials)
        local = {}
        for role, index in palette.items():
            local[role] = len(model.materials)
            model.materials.append(model.materials[index].copy())
        material_groups.append((name, range(offset, len(model.materials))))
        build(model, local)

    def split(doc):
        primitives = doc["meshes"][0]["primitives"]
        doc["scenes"], doc["nodes"], doc["meshes"] = [], [], []
        for index, (name, indices) in enumerate(material_groups):
            doc["scenes"].append({"name": name, "nodes": [index]})
            doc["nodes"].append({"name": name, "mesh": index})
            doc["meshes"].append({
                "name": name,
                "primitives": [p for p in primitives if p["material"] in indices],
            })

    model.write(output, configure_scene=split)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="hospital-lift-finishes-") as temp:
        folder = Path(temp)
        finish_maps(folder)
        for model in (landing(folder), leaf(folder, True), leaf(folder, False)):
            model.write(output)
        car(folder, output)


if __name__ == "__main__":
    main()
