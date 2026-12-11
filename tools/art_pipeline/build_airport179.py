"""Author the Prairie Transfer coach frontage using the project GLB builder.

Parts face local -Z, and their contact grade is Y=0. The wayfinding pylon
has a .596 by .198 m local bus window centered at (0, 1.620, -.217).
Place the live digits at Z=-.228. Place the tactile strip only on signed
boarding-edge cells. Its warning field occupies the front .61 m of the tile.
"""

from argparse import ArgumentParser
from functools import partial
from hashlib import sha256
from itertools import pairwise
import json
from math import cos, hypot, sin, sqrt
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_airport176 import box_clip
from build_court_props import Model, ROOT
from build_grocer164_fixtures import round_corners
from build_retail154_sales import stream
from build_transit172 import front_quad
from build_woodworks import axle, profile_box
from build_workshop157_bench import enamel, finish, grain, mapped


INK = (31, 54, 55)
PAPER = (245, 236, 215)
OCHRE = (235, 183, 102)
DISPLAY = (0., 1.620, -.217)
WINDOW = (.596, .198)
SHELTERS = {"shelter-compact": (5.8, 2.84), "shelter-full": (7.8, 2.84)}


def letter(draw, label, at, size, color=PAPER):
    draw.text(at, label, font=ImageFont.load_default(size=size),
              fill=color, anchor="mm")


def brand(draw, center):
    x, y = center
    draw.rounded_rectangle((x-55, y-43, x+55, y+43), 11, fill=(49, 91, 86))
    for shift in (-13, 4, 21):
        draw.line((x-31, y+shift, x-10, y+shift, x+5, y+shift-27,
                   x+35, y+shift-27), fill=OCHRE, width=7, joint="curve")


def signs(folder):
    fascia = Image.new("RGB", (1024, 128), INK)
    ink = ImageDraw.Draw(fascia)
    ink.line((0, 117, 1023, 117), fill=OCHRE, width=5)
    brand(ink, (71, 61))
    letter(ink, "PRAIRIE TRANSFER", (581, 63), 88)
    fascia.save(folder / "coach-fascia.png")

    heading = Image.new("RGB", (512, 256), INK)
    ink = ImageDraw.Draw(heading)
    brand(ink, (76, 84))
    letter(ink, "PRAIRIE", (320, 81), 77)
    ink.line((19, 154, 492, 154), fill=(130, 124, 84), width=3)
    letter(ink, "TRANSFER", (256, 199), 68, OCHRE)
    heading.save(folder / "coach-pylon.png")

    service = Image.new("RGB", (512, 64), (23, 37, 37))
    letter(ImageDraw.Draw(service), "LOCAL BUS", (256, 31), 54, OCHRE)
    service.save(folder / "coach-local-bus.png")

    guide = Image.new("RGB", (512, 512), PAPER)
    ink = ImageDraw.Draw(guide)
    ink.rectangle((7, 7, 504, 504), outline=(120, 113, 92), width=5)
    ink.rectangle((9, 9, 502, 93), fill=INK)
    letter(ink, "TOWN CONNECTIONS", (256, 49), 39)
    points = ((78, 272), (172, 272), (257, 213), (332, 213), (435, 272))
    ink.line(points, fill=(60, 111, 96), width=17, joint="curve")
    for x, y in (points[0], points[-1]):
        ink.ellipse((x-17, y-17, x+17, y+17), fill=OCHRE, outline=INK, width=6)
    letter(ink, "THIS BAY", (107, 318), 31, INK)
    letter(ink, "LOCAL BUS", (396, 323), 31, INK)
    ink.line((70, 390, 441, 390), fill=(137, 125, 98), width=4)
    letter(ink, "FOLLOW THE MARKED WALK", (256, 438), 32, INK)
    guide.save(folder / "coach-transfer-guide.png")


def concrete(x, y):
    sweep = cos(2.52*y + .14*sin(.31*x))
    quartz = sin(2.19*x-2.87*y)*sin(.53*x+3.13*y)
    return .39*sweep + .27*quartz + .21*cos(.055*x+.071*y)


def zinc(x, y):
    return .27*sin(y*.92+sin(x*.062)) + .31*enamel(x, y) + .18*cos(x*.075-y*.049)


def tactile_finish(folder):
    width, height = 512, 256
    color = Image.new("RGB", (width, height))
    normals = Image.new("RGB", (width, height))
    packed = Image.new("RGB", (width, height))

    def relief(x, y):
        dx = ((x+.5)/width) % .0625 - .03125
        dz = ((y+.5)/height*.61) % .061 - .0305
        distance = hypot(dx, dz)
        # Flattened 16 mm cap, 26 mm base and 5 mm rise.
        return min(.005, max(0., .013-distance))

    for y in range(height):
        for x in range(width):
            u = (relief(x-1, y)-relief(x+1, y))*width/2
            v = (relief(x, y+1)-relief(x, y-1))*height/(2*.61)
            length = sqrt(u*u+v*v+1)
            variation = concrete(x, y)
            tone = 6*variation + 320*relief(x, y)
            color.putpixel((x, y), tuple(round(c+tone) for c in (188, 135, 51)))
            normals.putpixel((x, y), tuple(round(127.5+127.5*k/length) for k in (u, v, 1.)))
            packed.putpixel((x, y), (255, round(190+variation*10), 0))
    color.save(folder / "coach-detectable-base.jpg", quality=92, subsampling=0)
    normals.save(folder / "coach-detectable-normal.png", compress_level=9)
    packed.save(folder / "coach-detectable-arm.png", compress_level=9)


def art(folder):
    signs(folder)
    finish(folder, "coach-zinc", (169, 176, 173), zinc, .12, 151, 143, 179001)
    finish(folder, "coach-coat", (49, 83, 78), enamel, .11, 126, 23, 179002)
    finish(folder, "coach-wood", (145, 103, 66), grain, .25, 169, 0, 179003)
    finish(folder, "coach-platform", (166, 157, 137), concrete, .24, 205, 0, 179004)
    tactile_finish(folder)


def print_face(model, name, texture):
    return model.material(name, (1., 1., 1.), .65, base=texture)


def shelter_materials(model):
    mat = {
        "roof": mapped(model, "Seamed mill zinc", "coach-zinc", metallic=1.),
        "frame": mapped(model, "Slate green powder coat", "coach-coat", metallic=1.),
        "wood": mapped(model, "Oiled outdoor ash", "coach-wood", metallic=0.),
        "base": mapped(model, "Buff exposed concrete plinths", "coach-platform", metallic=0.),
        "gasket": model.material("Graphite gaskets and roof shadow lines", (.045, .058, .058), .80),
        "bronze": model.material("Patinated bronze mounts and fasteners", (.408, .281, .120), .46, .61),
        "ivory": model.material("Ivory glazing collision bands", (.795, .760, .625), .62),
        "glass": model.material("Low-iron shelter windscreen", (.54, .76, .74), .25),
        "lamp": model.material("Warm white fluted light diffusers", (.826, .781, .591), .47),
        "fascia": print_face(model, "Vitrefied canopy route identification", "coach-fascia.png"),
    }
    glass = model.materials[mat["glass"]]
    glass["pbrMetallicRoughness"]["baseColorFactor"][3] = .24
    glass.update(alphaMode="BLEND", doubleSided=True)
    model.materials[mat["ivory"]]["doubleSided"] = True
    model.materials[mat["lamp"]]["emissiveFactor"] = (.41, .313, .132)
    return mat


def frame(model, mat, x, z):
    round_corners(model, mat["base"], (x, .070, z), (.32, .140, .29), .042)
    model.box(mat["bronze"], (x, .15, z), (.226, .025, .202))
    model.box(mat["frame"], (x, 1.303, z), (.126, 2.293, .126))
    for dx in (-.083, .083):
        for dz in (-.073, .073):
            axle(model, mat["gasket"], (x+dx, .174, z+dz), 1, .022, .017, 8)


def back_wall(model, mat, bays):
    for x0, x1 in pairwise(bays):
        lo, hi, z = x0+.067, x1-.067, 1.13
        mid, span = (lo+hi)/2, hi-lo
        model.box(mat["frame"], (mid, .45, z), (span, .61, .060))
        for y in (.256, .386, .516, .646):
            model.box(mat["wood"], (mid, y, z-.033), (span-.067, .092, .033))
        for y in (.764, 2.173):
            model.box(mat["gasket"], (mid, y, z), (span, .057, .100))
        front_quad(model, mat["glass"], z, lo, hi, .792, 2.144)
        for y in (1.151, 1.204):
            front_quad(model, mat["ivory"], z-.003, lo+.019, hi-.019, y, y+.016)
        model.box(mat["gasket"], (mid, 1.466, z), (.042, 1.351, .062))


def end_walls(model, mat, ends):
    for x in ends:
        for y in (.764, 2.173):
            model.box(mat["gasket"], (x, y, .72), (.092, .057, .820))
        model.box(mat["frame"], (x, 1.461, .308), (.070, 1.489, .067))
        # Partial return keeps the side opening and the frontal route to the bay.
        model.quad(mat["glass"], ((x, .792, 1.110), (x, .792, .342),
                                  (x, 2.144, .342), (x, 2.144, 1.110)))
        for y in (1.151, 1.204):
            xv = x - .004 if x > 0 else x + .004
            model.quad(mat["ivory"], ((xv, y, 1.104), (xv, y, .347),
                                      (xv, y+.016, .347), (xv, y+.016, 1.104)))


def bench(model, mat, x, width):
    for post in (x-width*.37, x+width*.37):
        round_corners(model, mat["frame"], (post, .209, .787), (.116, .418, .304), .033)
        model.box(mat["gasket"], (post, .417, .688), (.145, .056, .528))
        for z in (.705, .875):
            axle(model, mat["bronze"], (post, .431, z), 1, .028, .017, 8)
    for z in (.455, .552, .649, .746, .843):
        round_corners(model, mat["wood"], (x, .465, z), (width, .055, .084), .023)
    for y, z in ((.671, .858), (.780, .889), (.889, .916)):
        round_corners(model, mat["wood"], (x, y, z), (width, .091, .050), .022)
    for side in (-1, 1):
        bracket = x+side*(width*.46)
        model.box(mat["frame"], (bracket, .572, .826), (.051, .164, .047))
        round_corners(model, mat["wood"], (bracket, .672, .660), (.070, .043, .370), .018)


def roof(model, mat, width, bays):
    roof_profile = [(2.503, -1.394), (2.487, -.88), (2.386, 1.379),
                    (2.507, 1.379), (2.766, -1.394)]
    profile_box(model, mat["roof"], (-width/2, width/2), roof_profile)
    model.box(mat["gasket"], (0., 2.511, -1.398), (width-.050, .045, .040))
    model.box(mat["frame"], (0., 2.633, -1.403), (width-.028, .203, .030))
    model.box(mat["roof"], (0., 2.749, -1.406), (width, .033, .026))
    model.box(mat["frame"], (0., 2.459, 1.362), (width-.050, .116, .092))
    sign_width = 3.08 if width > 6 else 2.83
    front_quad(model, mat["fascia"], -1.419, -sign_width/2, sign_width/2, 2.532, 2.731)
    for bay_start, bay_end in pairwise(bays):
        for x in (bay_start, (bay_start+bay_end)/2):
            profile_box(model, mat["roof"], (x-.016, x+.016),
                        [(2.763, -1.352), (2.510, 1.333), (2.536, 1.333), (2.789, -1.352)])
        center = (bay_start+bay_end)/2
        model.box(mat["gasket"], (center, 2.427, -.036), (.543, .048, .181))
        round_corners(model, mat["lamp"], (center, 2.401, -.036), (.473, .016, .138), .021)
    for x in bays:
        profile_box(model, mat["frame"], (x-.048, x+.048),
                    [(2.442, -1.178), (2.310, 1.132), (2.437, 1.132), (2.532, -1.178)])
    # Rear downpipe discharges to the non-boarding edge.
    model.box(mat["roof"], (bays[0], 1.367, 1.292), (.051, 2.161, .056))
    model.box(mat["roof"], (bays[0], .276, 1.327), (.051, .097, .093))


def shelter(folder, variant):
    width, _ = SHELTERS[variant]
    model = Model(f"airport179-{variant}", folder)
    mat = shelter_materials(model)
    edge = width/2-.225
    bays = (-edge, -edge/3, edge/3, edge)
    for x in bays:
        frame(model, mat, x, 1.13)
    back_wall(model, mat, bays)
    end_walls(model, mat, (bays[0], bays[-1]))
    roof(model, mat, width, bays)
    bench(model, mat, -1.57 if width > 6 else -1.29, 2.36 if width > 6 else 1.91)
    if width > 6:
        bench(model, mat, 2.32, 1.34)
    return model


def pylon(folder):
    m = Model("airport179-pylon", folder)
    steel = mapped(m, "Textured evergreen shell", "coach-coat", metallic=1.)
    stone = mapped(m, "Warm aggregate shoe", "coach-platform", metallic=0.)
    bronze = m.material("Brushed copper alloy edges", (.49, .322, .132), .41, .60)
    gasket = m.material("Matte socket gasket and protective surround", (.045, .060, .056), .76)
    lens = m.material("Smoked LED glass", (.013, .019, .017), .42)
    title = print_face(m, "Transfer pylon vitreous heading", "coach-pylon.png")
    label = print_face(m, "Local bus display row", "coach-local-bus.png")
    guide = print_face(m, "Schematic showing the two existing contacts", "coach-transfer-guide.png")

    round_corners(m, stone, (0., .066, .002), (.938, .132, .468), .054)
    round_corners(m, bronze, (0., .145, .008), (.827, .033, .346), .043)
    round_corners(m, steel, (0., 1.164, -.016), (.826, 2.008, .259), .029)
    round_corners(m, bronze, (0., 2.168, -.021), (.868, .055, .303), .035)
    round_corners(m, steel, (0., 2.207, -.026), (.891, .030, .328), .043)
    front_quad(m, title, -.147, -.371, .371, 1.803, 2.119)
    front_quad(m, guide, -.149, -.354, .354, .689, 1.411)
    front_quad(m, guide, .115, -.354, .354, .689, 1.411, rear=True)
    m.box(gasket, (0., 1.624, -.160), (.744, .331, .041))
    m.box(bronze, (0., DISPLAY[1], -.190), (.634, .227, .029))
    front_quad(m, lens, DISPLAY[2], -WINDOW[0]/2, WINDOW[0]/2,
               DISPLAY[1]-WINDOW[1]/2, DISPLAY[1]+WINDOW[1]/2)
    front_quad(m, label, -.187, -.286, .286, 1.728, 1.799)
    m.box(bronze, (0., .428, -.151), (.508, .029, .017))
    for x in (-.380, .380):
        for y in (.645, 1.443, 1.798, 2.116):
            axle(m, bronze, (x, y, -.151), 2, .014, .011, 7)
    return m


def platform(folder, tactile):
    part = "tactile-edge" if tactile else "platform"
    model = Model(f"airport179-{part}", folder)
    pad = mapped(model, "Broomed concrete with small mineral grains", "coach-platform", metallic=0.)
    mortise = model.material("Dark control-joint mortar", (.213, .194, .161), .88)
    model.box(mortise, (0., -.022, 0.), (1., .044, 1.))
    model.box(pad, (0., -.005, 0.), (.994, .011, .994))
    if tactile:
        amber = mapped(model, "Cast ochre truncated-dome surface", "coach-detectable", metallic=0.)
        model.box(amber, (0., -.002, -.192), (.994, .006, .611))
    return model


def configure(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Transfer coach frontage"
    doc["asset"]["extras"] = {"metersPerUnit": 1.0, "publicFront": "-Z"}


def inspect(path, name):
    raw = path.read_bytes()
    length = unpack_from("<I", raw, 12)[0]
    doc, payload = json.loads(raw[20:20+length]), raw[28+length:]
    assert not any("uri" in image for image in doc.get("images", ()))
    triangles = []
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            positions = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
            indices = [i for (i,) in stream(doc, payload, primitive["indices"], "<H")]
            triangles.extend(tuple(positions[i] for i in indices[k:k+3])
                             for k in range(0, len(indices), 3))
    axes = tuple(zip(*(p for triangle in triangles for p in triangle)))
    lower, upper = tuple(map(min, axes)), tuple(map(max, axes))
    eps = .00003
    report = {"min": [round(x, 6) for x in lower], "max": [round(x, 6) for x in upper],
              "triangles": len(triangles), "sha256": sha256(raw).hexdigest()}
    if name in SHELTERS:
        w, d = SHELTERS[name]
        assert abs(lower[1]) < eps and upper[1] <= 2.79+eps
        assert max(-lower[0], upper[0]) <= w/2+eps and max(-lower[2], upper[2]) <= d/2+eps
        # Open 1.24 m to the front edge. A separate sheltered 0.76×1.22 m
        # waiting space extends into the opening from the positive-X bay.
        front = ((0, -w/2+.043, w/2-.043), (1, .025, 2.20), (2, -1.39, -.15))
        waiting = ((0, .252, 1.012), (1, .025, 2.20), (2, -.380, .840))
        assert not any(box_clip(triangle, front) for triangle in triangles), (path.name, "entry")
        assert not any(box_clip(triangle, waiting) for triangle in triangles), (path.name, "waiting")
        report["contact_footprint"] = [6 if w < 6 else 8, 3]
        report["waiting_space"] = {"x": [.252, 1.012], "z": [-.380, .840]}
    elif name == "pylon":
        assert max(-lower[0], upper[0]) <= .469+eps and max(-lower[2], upper[2]) <= .236+eps
        assert abs(lower[1]) < eps and upper[1] <= 2.23+eps
        window = {(x, y, DISPLAY[2]) for x in (-WINDOW[0]/2, WINDOW[0]/2)
                  for y in (DISPLAY[1]-WINDOW[1]/2, DISPLAY[1]+WINDOW[1]/2)}
        points = {tuple(round(value, 5) for value in p) for tri in triangles for p in tri}
        assert {tuple(round(value, 5) for value in p) for p in window} <= points
        report["display"] = {"center": DISPLAY, "size": WINDOW, "projection_z": -.228}
    else:
        assert all(abs(bound) <= .5+eps for bound in (lower[0], upper[0], lower[2], upper[2]))
        assert -.044-eps <= lower[1] < 0. and 0. <= upper[1] <= .006+eps
    return report


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    builders = {name: partial(shelter, variant=name) for name in SHELTERS}
    builders.update({"pylon": pylon, "platform": partial(platform, tactile=False),
                     "tactile-edge": partial(platform, tactile=True)})
    report = {}
    with TemporaryDirectory(prefix="prairie-transfer-coach-") as scratch:
        folder = Path(scratch)
        art(folder)
        for name, build in builders.items():
            model = build(folder)
            model.write(args.output, configure_scene=configure)
            report[model.name] = inspect(args.output / f"{model.name}.glb", name)
    if args.report:
        args.report.parent.mkdir(exist_ok=True, parents=True)
        args.report.write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")


if __name__ == "__main__":
    main()
