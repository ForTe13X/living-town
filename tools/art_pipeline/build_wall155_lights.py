"""Build original wall luminaires in metres, with the mounting plane at Z=0."""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import cos, sin, tau
from pathlib import Path
from random import Random
import struct
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT


def texture_inputs(folder):
    rng = Random(155321)
    for name, base, pitches, roughness in (
        ("brass", (173, 132, 78), (0.05, 0.63), 129),
        ("enamel", (104, 126, 115), (0.19, 0.29), 151),
        ("opal", (230, 213, 181), (0.72, 0.05), 103),
        ("glass", (200, 221, 212), (0.64, 0.01), 114),
    ):
        color = Image.new("RGB", (96, 64))
        packed = Image.new("RGB", color.size)
        for y in range(color.height):
            for x in range(color.width):
                broad = 4 * cos((x * pitches[0] + y * pitches[1]) * tau)
                fine = rng.randrange(-4, 5)
                edge = min(x, y, color.width - x - 1, color.height - y - 1) < 3
                color.putpixel((x, y), tuple(round(c + broad + fine - 3 * edge) for c in base))
                packed.putpixel((x, y), (255, round(roughness - broad + fine), 255))
        color.save(folder / f"wall155-{name}.png")
        packed.save(folder / f"wall155-{name}-arm.png")


def finish(model, name, texture, metallic=0., glow=None):
    stem = f"wall155-{texture}"
    index = model.material(name, (1., 1., 1.), 1., metallic,
                           base=f"{stem}.png", arm=f"{stem}-arm.png")
    if glow is not None:
        model.materials[index]["emissiveFactor"] = glow
    return index


def beveled_case(model, material, center, rings):
    """Beveled octagonal sections with planar capped faces and nominal millimetre offsets."""
    cx, cy, cz = center

    def ring(depth, width, height, corner):
        x, y = width / 2, height / 2
        return [(cx + a, cy + b, cz + depth) for a, b in (
            (-x + corner, -y), (x - corner, -y), (x, -y + corner), (x, y - corner),
            (x - corner, y), (-x + corner, y), (-x, y - corner), (-x, -y + corner),
        )]

    sections = [ring(*row) for row in rings]
    for a, b in zip(sections, sections[1:]):
        for i in range(8):
            j = (i + 1) % 8
            model.quad(material, (a[i], a[j], b[j], b[i]))
    quads = ((0, 1, 2, 7), (7, 2, 3, 6), (6, 3, 4, 5))
    for quad in quads:
        model.quad(material, tuple(sections[0][i] for i in reversed(quad)))
        model.quad(material, tuple(sections[-1][i] for i in quad))


def rounded_hood(model, material, profile, center_z, sides=24):
    """Turn a shallow elliptical shell around Y with a continuous circumferential UV."""
    rings = [
        [(rx * cos(tau * i / sides), y, center_z + rz * sin(tau * i / sides))
         for i in range(sides)]
        for y, rx, rz in profile
    ]
    for ring_index, (low, high) in enumerate(zip(rings, rings[1:])):
        v0 = ring_index / (len(rings) - 1)
        v1 = (ring_index + 1) / (len(rings) - 1)
        for i in range(sides):
            j = (i + 1) % sides
            model.quad(material, (low[j], low[i], high[i], high[j]),
                       ((i + 1) / sides, v0, i / sides, v1))


def mounting_screws(model, head, slot, x, y, z):
    beveled_case(model, head, (x, y, z),
                 [(0., .019, .019, .004), (.006, .016, .016, .003)])
    model.box(slot, (x, y, z + .006), (.012, .0025, .0018))


def opal_fixture(folder):
    model = Model("wall155-opal", folder)
    brown = model.material("Oiled bronze backplate", (.23, .132, .065), .57, .63)
    brass = finish(model, "Brushed brass hood and trim", "brass", .62)
    porcelain = model.material("Glazed cream ceramic saddle", (.79, .714, .566), .37)
    milk = finish(model, "Warm fluted opal", "opal", glow=[.36, .25, .13])
    black = model.material("Dark washer and screw slots", (.063, .043, .027), .70, .20)

    beveled_case(model, brown, (0, 0, 0), [
        (-.006, .346, .302, .028), (.011, .346, .302, .028), (.020, .329, .285, .024),
    ])
    beveled_case(model, brass, (0, 0, 0), [
        (.019, .274, .248, .029), (.027, .258, .232, .025),
    ])
    for x in (-.138, .138):
        for y in (-.091, .091):
            mounting_screws(model, brass, black, x, y, .019)

    # A ceramic saddle rises from the wall casting and fully seats the shade.
    beveled_case(model, porcelain, (0, -.054, 0), [
        (.020, .205, .121, .019), (.049, .205, .121, .019), (.108, .144, .086, .014),
    ])
    center = .112
    rounded_hood(model, milk, [
        (-.131, .105, .049), (-.113, .147, .067), (-.080, .185, .084),
        (-.034, .200, .092), (.011, .209, .096),
    ], center)
    # The spun shade forms a single rolled lip and extends toward the wall.
    rounded_hood(model, brass, [
        (.005, .207, .094), (.013, .217, .104), (.026, .217, .104),
        (.040, .209, .101), (.082, .191, .095), (.113, .154, .079),
        (.132, .099, .062), (.143, .036, .035),
    ], center)
    beveled_case(model, brown, (0, .139, center), [
        (-.031, .073, .016, .005), (.032, .073, .016, .005), (.037, .065, .012, .004),
    ])
    # The round brass skirt covers the smaller underside of the opal globe.
    rounded_hood(model, brass, [
        (-.149, .030, .020), (-.145, .098, .045), (-.137, .112, .053), (-.126, .110, .053),
    ], center, sides=20)
    return model


def guarded_fixture(folder):
    model = Model("wall155-guarded", folder)
    enamel = finish(model, "Hammered sage enamel", "enamel", .22)
    frame = model.material("Cast guard rail", (.17, .245, .221), .52, .47)
    zinc = model.material("Zinc fastener and pressed edges", (.49, .54, .50), .42, .63)
    rubber = model.material("Black rubber lamp gasket", (.039, .051, .048), .89)
    lens = finish(model, "Ribbed white utility glass", "glass", glow=[.25, .34, .29])

    beveled_case(model, enamel, (0, 0, 0), [
        (-.006, .510, .322, .035), (.014, .510, .322, .035),
        (.069, .478, .296, .031), (.101, .461, .281, .028),
    ])
    beveled_case(model, rubber, (0, 0, 0), [
        (.100, .431, .248, .025), (.111, .425, .242, .025),
    ])
    beveled_case(model, lens, (0, 0, 0), [
        (.108, .416, .230, .024), (.143, .416, .230, .024),
        (.176, .372, .193, .018), (.182, .352, .171, .016),
    ])
    for x in (-.187, .187):
        for y in (-.113, .113):
            # End brackets join the cage to the casting through its dark gasket.
            beveled_case(model, frame, (x, y, 0), [
                (.097, .047, .045, .006), (.160, .043, .040, .005),
            ])
    for y in (-.100, .100):
        model.box(frame, (0, y, .185), (.405, .018, .026))
        model.box(zinc, (0, y, .198), (.374, .004, .003))
    for x in (-.160, -.080, 0, .080, .160):
        model.box(frame, (x, 0, .194), (.012, .188, .019))
    for y in (-.071, .071):
        for x in (-.222, .222):
            mounting_screws(model, zinc, rubber, x, y, .091)
    return model


def inspect(path):
    glb = path.read_bytes()
    assert struct.unpack_from("<4sII", glb) == (b"glTF", 2, len(glb))
    json_bytes, kind = struct.unpack_from("<I4s", glb, 12)
    assert kind == b"JSON"
    data = json.loads(glb[20:20 + json_bytes])
    binary = memoryview(glb)[28 + json_bytes:]

    def accessor(index, row):
        a = data["accessors"][index]
        view = data["bufferViews"][a["bufferView"]]
        return tuple(struct.iter_unpack(row, binary[view["byteOffset"]:
                                                    view["byteOffset"] + view["byteLength"]]))

    all_vertices = []
    triangles = 0
    coplanar_back_area = 0.
    for prim in data["meshes"][0]["primitives"]:
        verts = accessor(prim["attributes"]["POSITION"], "<fff")
        all_vertices.extend(verts)
        indices = accessor(prim["indices"], "<HHH")
        triangles += len(indices)
        for triangle in indices:
            a, b, c = (verts[i] for i in triangle)
            if all(abs(p[2] + .006) < .000001 for p in (a, b, c)):
                coplanar_back_area += abs((b[0] - a[0]) * (c[1] - a[1])
                                          - (b[1] - a[1]) * (c[0] - a[0])) / 2
    minimum = [round(min(column), 6) for column in zip(*all_vertices)]
    maximum = [round(max(column), 6) for column in zip(*all_vertices)]
    assert minimum[2] == -.006 and maximum[2] <= .224
    assert maximum[0] - minimum[0] <= .55 and maximum[1] - minimum[1] <= .42
    assert 0 < triangles <= 1500 and coplanar_back_area >= .095
    return dict(sha256=sha256(glb).hexdigest(), triangles=triangles, minimum_m=minimum,
                maximum_m=maximum, embedded_images=len(data["images"]),
                back_contact_area_m2=round(coplanar_back_area, 6))


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--receipt", type=Path)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    proof = {}
    with TemporaryDirectory() as temp:
        folder = Path(temp)
        texture_inputs(folder)
        for build in (opal_fixture, guarded_fixture):
            model = build(folder)
            model.write(options.output)
            asset = options.output / f"{model.name}.glb"
            proof[asset.name] = inspect(asset)
    if options.receipt is not None:
        options.receipt.parent.mkdir(parents=True, exist_ok=True)
        options.receipt.write_text(json.dumps(proof, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
