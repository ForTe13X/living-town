"""Build an original warehouse receiving gate control station.

The pivot is the mounting wall at ground height. Use +Y up and -Z outward.
The chassis, warning horn and conduit share one static glTF scene.
Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_works81_receiving_control.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_frontage75_receiving_wall import bent_conduit, face


ASSET = "works81-receiving-control"


def make_textures(folder):
    rng = Random(81190)
    for name, size, base in [
        ("enclosure", (384, 324), (85, 103, 103)),
        ("panel", (480, 570), (50, 65, 64)),
        ("horn", (208, 164), (150, 120, 60)),
    ]:
        image = Image.new("RGB", size)
        width, height = size
        pixels = image.load()
        for y in range(height):
            for x in range(width):
                grain = 3 * sin(x / 13 + y / 45) + 5 * sin(y / 49 - cos(x / 71))
                noise = rng.randrange(-4, 5)
                pixels[x, y] = tuple(round(value + grain + noise) for value in base)

        draw = ImageDraw.Draw(image)
        if name == "panel":
            cream = (228, 213, 177)
            yellow = (185, 147, 70)
            ink = (37, 49, 46)
            draw.rectangle((12, 12, 467, 557), outline=(123, 137, 122), width=3)
            draw.rectangle((28, 26, 451, 130), fill=yellow)
            draw.line((29, 128, 450, 128), fill=(221, 189, 110), width=4)
            draw.text((240, 77), "BAY CONTROL", fill=ink,
                      font=ImageFont.load_default(size=59), anchor="mm")
            for x, y, text in [(117, 402, "STOP"), (354, 300, "RAISE"), (354, 472, "LOWER")]:
                draw.text((x, y), text, fill=cream,
                          font=ImageFont.load_default(size=36), anchor="mm")
            for base_y in (201, 374):
                draw.rounded_rectangle((318, base_y - 35, 390, base_y + 35),
                                       radius=12, outline=(141, 150, 126), width=3)
            draw.line((26, 495, 454, 495), fill=(139, 143, 113), width=2)
            draw.text((240, 526), "STAND CLEAR", fill=cream,
                      font=ImageFont.load_default(size=34), anchor="mm")
        else:
            for _ in range(280):
                x, y = rng.randrange(width), rng.randrange(height)
                if name == "enclosure" and 24 < x < width - 24 and 26 < y < height - 26:
                    continue
                end = min(width - 1, x + rng.randrange(2, 7))
                score = rng.randrange(3, 18)
                color = tuple(max(0, shade - score) for shade in pixels[x, y])
                if not rng.randrange(5):
                    color = (111, 83, 59) if name == "enclosure" else (192, 157, 87)
                draw.line((x, y, end, y + 1), fill=color)
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)


def door_shell(model, enamel, edges):
    """A clipped metal door with a folded edge and a recessed face."""
    outline = [(.155, 1.024), (-.155, 1.024), (-.185, 1.054), (-.185, 1.488),
               (-.155, 1.518), (.155, 1.518), (.185, 1.488), (.185, 1.054)]
    rear = [(x, y, -.063) for x, y in outline]
    fold = [(x, y, -.100) for x, y in outline]
    face_rim = [(x * .975, 1.271 + (y - 1.271) * .98, -.111) for x, y in outline]
    for lower, upper, material in [(rear, fold, edges), (fold, face_rim, enamel)]:
        for i in range(len(lower)):
            j = (i + 1) % len(lower)
            model.quad(material, [lower[i], lower[j], upper[j], upper[i]])
    for i in range(0, len(face_rim), 2):
        model.quad(enamel, [(0, 1.271, -.111), face_rim[i],
                            face_rim[i + 1], face_rim[(i + 2) % len(face_rim)]])


def circular_hardware(model, mat, x, y, profile, sides=12):
    """Turn a bezel or button out of the panel along the exterior axis."""
    rim = [
        [(x + radius * cos(tau * i / sides), y + radius * sin(tau * i / sides), z)
         for i in range(sides)]
        for z, radius in profile
    ]
    for back, front in pairwise(rim):
        for i in range(sides):
            j = (i + 1) % sides
            model.quad(mat, [back[i], front[i], front[j], back[j]])
    centre = (x, y, profile[-1][0])
    for i in range(0, sides, 2):
        model.quad(mat, [centre, rim[-1][(i + 2) % sides], rim[-1][i + 1], rim[-1][i]])


def warn_horn(model, finish, dark, edge, metal):
    """Folded warning horn tilted slightly downwards from its wall plate."""
    x, y, z = .107, 2.255, -.031
    tilt = .18
    n = 16

    def point(depth, dx, dy):
        return x + dx, y - depth * sin(tilt) + dy * cos(tilt), z - depth * cos(tilt) - dy * sin(tilt)

    def rim(depth, rx, ry):
        return [point(depth, rx * cos(tau * i / n), ry * sin(tau * i / n)) for i in range(n)]

    rings = [rim(d, rx, ry) for d, rx, ry in [
        (.008, .041, .040), (.050, .061, .049), (.100, .105, .063),
        (.137, .129, .081), (.139, .119, .072), (.107, .080, .050),
    ]]
    for index, (a, b) in enumerate(pairwise(rings)):
        material = finish if index < 3 else edge if index == 3 else dark
        for i in range(n):
            j = (i + 1) % n
            model.quad(material, [a[i], b[i], b[j], a[j]])
    centre = point(.107, 0, 0)
    bottom = rings[-1]
    for i in range(0, n, 2):
        model.quad(dark, [centre, bottom[(i + 2) % n], bottom[i + 1], bottom[i]])
    for offset, extent in [(-.021, .050), (0, .060), (.021, .050)]:
        model.quad(metal, [point(.110, extent, offset - .003), point(.110, -extent, offset - .003),
                           point(.110, -extent, offset + .003), point(.110, extent, offset + .003)])


def receiving_control(folder):
    model = Model(ASSET, folder)
    enclosure = model.material("Weathered blue-grey enclosure enamel", (1, 1, 1), .64, .16,
                                base="enclosure.jpg")
    edges = model.material("End-fold steel", (.16, .21, .22), .62, .34)
    steel = model.material("Dull zinc conduit and fixings", (.38, .403, .366), .56, .59)
    plate = model.material("Painted raised control legend", (1, 1, 1), .73, base="panel.jpg")
    dark = model.material("Charcoal horn recess and Bakelite bezels", (.059, .064, .054), .72)
    red = model.material("Weathered red stop button", (.58, .135, .093), .35)
    green = model.material("Tarnished green actuator", (.235, .45, .29), .42)
    ivory = model.material("Pale polymer actuator", (.62, .62, .48), .45)
    yellow = model.material("Ochre enamel horn shell", (1, 1, 1), .61, .18, base="horn.jpg")
    lip = model.material("Rolled ochre horn rim", (.43, .32, .148), .66, .29)

    for y in (1.102, 1.453):
        model.box(edges, (0, y, -.014), (.498, .062, .028))
        for x in (-.222, .222):
            model.box(steel, (x, y, -.032), (.030, .024, .014))
    model.box(enclosure, (0, 1.278, -.037), (.356, .482, .073))
    door_shell(model, enclosure, edges)
    face(model, plate, -.166, .166, 1.047, 1.493, -.112)
    model.box(enclosure, (0, 1.524, -.066), (.391, .036, .111))
    model.box(edges, (0, 1.519, -.121), (.392, .017, .012))
    for y in (1.119, 1.410):
        model.box(edges, (-.180, y, -.086), (.025, .065, .036))
        model.box(steel, (-.188, y, -.086), (.019, .028, .036))
    for x in (-.156, .156):
        for y in (1.061, 1.478):
            model.box(steel, (x, y, -.115), (.010, .011, .007))

    circular_hardware(model, dark, .085, 1.261, [(-.112, .060), (-.131, .060), (-.136, .049)])
    circular_hardware(model, red, .085, 1.261, [(-.134, .036), (-.149, .039), (-.161, .049), (-.177, .043)])
    for y, mat in ((1.336, green), (1.201, ivory)):
        circular_hardware(model, dark, -.079, y, [(-.112, .031), (-.129, .031), (-.132, .024)])
        circular_hardware(model, mat, -.079, y, [(-.129, .020), (-.149, .021), (-.153, .018)])
    for y, sign in ((1.336, 1), (1.201, -1)):
        face(model, dark, -.082, -.076, y - .007, y + .007, -.154)
        point = [
            (-.070, y + sign * .001, -.154),
            (-.088, y + sign * .001, -.154),
            (-.080, y + sign * .010, -.154),
            (-.078, y + sign * .010, -.154),
        ]
        model.quad(dark, point if sign > 0 else point[::-1])

    model.box(steel, (.072, 1.018, -.032), (.034, .022, .036))
    bent_conduit(model, steel, [
        (.072, 1.017, -.027), (.072, .903, -.027),
        (.085, .866, -.027), (.117, .840, -.027), (.146, .837, -.027),
    ], .012)
    model.box(edges, (.173, .808, -.019), (.115, .084, .038))
    model.box(steel, (.171, .811, -.043), (.097, .063, .013))

    model.box(steel, (-.098, 1.532, -.032), (.038, .022, .033))
    bent_conduit(model, steel, [
        (-.098, 1.534, -.027), (-.098, 2.133, -.027), (-.082, 2.175, -.027),
        (-.040, 2.206, -.027), (.012, 2.211, -.027), (.111, 2.211, -.027),
    ], .013)
    for y in (1.680, 1.947, 2.085):
        model.box(edges, (-.098, y, -.017), (.065, .028, .034))
        model.box(steel, (-.098, y, -.030), (.035, .018, .020))
    model.box(edges, (.118, 2.234, -.015), (.164, .149, .030))
    model.box(steel, (.107, 2.257, -.038), (.076, .059, .044))
    for x in (.049, .184):
        model.box(steel, (x, 2.273, -.034), (.019, .022, .012))
    warn_horn(model, yellow, dark, lip, steel)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="works81-control-") as temporary:
        folder = Path(temporary)
        make_textures(folder)
        receiving_control(folder).write(args.output)


if __name__ == "__main__":
    main()
