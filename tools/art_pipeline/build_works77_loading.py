"""Build the original Works warehouse roller door in metres.

The frame and shutter share the portal centre at its floor and wall plane.
Local +Y is up and -Z faces the service approach. The frame is 3 m wide.
Its rectangular opening is 2.72 m wide and 3.00 m tall. The closed shutter
is 3.02 m tall so its upper edge disappears behind the housing.

Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_works77_loading.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT


def steel_textures(folder):
    rng = Random(197701)
    finishes = {
        "zinc": ((143, 151, 145), (640, 420)),
        "housing": ((72, 90, 85), (480, 192)),
        "warning": ((191, 153, 72), (144, 512)),
        "label": ((51, 65, 56), (750, 158)),
    }
    for name, (base, size) in finishes.items():
        image = Image.new("RGB", size)
        width, height = size
        pixels = image.load()
        for y in range(height):
            for x in range(width):
                tint = base
                if name == "warning" and ((y - 1.15 * x) % 164) < 71:
                    tint = (48, 53, 46)
                grain = 5 * sin(x / 102 + y / 18) + 3 * sin(x / 25 - y / 39)
                speckle = rng.randrange(-5, 6)
                pixels[x, y] = tuple(round(channel + grain + speckle) for channel in tint)
        draw = ImageDraw.Draw(image)
        if name == "label":
            ink = (232, 218, 172)
            faded = (163, 140, 83)
            draw.rectangle((13, 11, 736, 146), outline=faded, width=5)
            draw.rectangle((557, 20, 727, 137), fill=(181, 148, 79))
            draw.text((283, 78), "LOADING", fill=ink, anchor="mm",
                      font=ImageFont.load_default(size=93), stroke_width=1)
            draw.text((642, 80), "01", fill=(37, 49, 43), anchor="mm",
                      font=ImageFont.load_default(size=82))
        else:
            for _ in range(370):
                x, y = rng.randrange(width), rng.randrange(height)
                strength = rng.randrange(3, 16)
                span = rng.randrange(2, 12)
                if name == "zinc":
                    end = min(width - 1, x + span), y
                    color = tuple(max(0, p - strength) for p in pixels[x, y])
                else:
                    end = x, min(height - 1, y + span)
                    color = tuple(min(255, p + strength) for p in pixels[x, y])
                draw.line((x, y, *end), fill=color)
        image.save(folder / f"{name}.jpg", quality=92, subsampling=0)


def face(model, mat, left, right, bottom, top, depth, uv=(0, 0, 1, 1)):
    model.quad(mat, [(right, bottom, depth), (left, bottom, depth),
                     (left, top, depth), (right, top, depth)], uv)


def roller_housing(model, steel, paint):
    """A folded casing with a return behind the tracks and no floor lip."""
    outline = [(3.000, .095), (3.000, -.110), (3.048, -.180),
               (3.414, -.180), (3.531, -.115), (3.580, -.006),
               (3.580, .130), (3.068, .130)]
    left, right = -1.5, 1.5
    for i, (y, z) in enumerate(outline):
        yy, zz = outline[(i + 1) % len(outline)]
        material = paint if i in (1, 2, 3, 4) else steel
        model.quad(material, [(right, y, z), (left, y, z),
                              (left, yy, zz), (right, yy, zz)])
    for x in (left, right):
        centre = (x, 3.275, -.01)
        for i in range(0, len(outline), 2):
            edge = [(x, *outline[(i + j) % len(outline)]) for j in range(3)]
            model.quad(steel, [centre, *(edge if x > 0 else edge[::-1])])


def loading_frame(folder, *, name="works77-loading-frame", bay_number=1):
    model = Model(name, folder)
    painted = model.material("Oxidized dark green roller housing", (1, 1, 1),
                             .68, .11, base="housing.jpg")
    steel = model.material("Dark hot-rolled jamb channel", (.22, .264, .24), .57, .44)
    zinc = model.material("Galvanized guide lip and mounting tabs", (.49, .51, .44), .52, .49)
    rubber = model.material("Recessed dock impact bumper", (.045, .053, .043), .88)
    stripe = model.material("Weathered ochre visibility stripes", (1, 1, 1), .77, base="warning.jpg")
    plaque = model.material(f"Painted loading bay {bay_number:02d} plate", (1, 1, 1), .71, base="label.jpg")

    for sign in (-1, 1):
        cx = sign * 1.43
        model.box(steel, (cx, 1.530, .012), (.140, 3.060, .268))
        model.box(zinc, (sign * 1.385, 1.521, -.103), (.050, 3.042, .057))
        model.box(zinc, (sign * 1.478, 1.537, -.113), (.038, 3.074, .046))
        model.box(rubber, (cx, .211, -.142), (.115, .422, .100))
        for y in (.095, .185, .275, .365):
            model.box(steel, (cx, y, -.184), (.095, .013, .025))
        face(model, stripe, cx - .052, cx + .052, .475, 1.445, -.124)
        for y in (.478, 1.444, 2.245, 2.932):
            for dx in (-.028, .028):
                model.box(zinc, (cx + dx, y, -.127), (.016, .021, .014))
        model.box(zinc, (cx, 3.246, -.181), (.073, .220, .018))
        for y in (3.176, 3.320):
            model.box(steel, (cx, y, -.190), (.026, .025, .016))

    roller_housing(model, steel, painted)
    model.box(zinc, (0, 3.101, -.180), (2.812, .034, .034))
    for x in (-1.13, -.73, .73, 1.13):
        model.box(steel, (x, 3.101, -.201), (.032, .018, .011))
    model.box(steel, (0, 3.286, -.182), (1.152, .254, .030))
    face(model, plaque, -.561, .561, 3.173, 3.400, -.198)
    for x in (-.537, .537):
        for y in (3.193, 3.380):
            model.box(zinc, (x, y, -.201), (.014, .014, .011))
    return model


def loading_shutter(folder):
    model = Model("works77-loading-shutter", folder)
    zinc = model.material("Brushed corrugated zinc slats", (1, 1, 1), .55, .30, base="zinc.jpg")
    folds = model.material("Deep returned shutter joints", (.24, .27, .25), .57, .38)
    rail = model.material("Deep green shutter foot channel", (.25, .32, .28), .62, .30)
    rubber = model.material("Roller shutter black brush seal", (.045, .049, .042), .88)
    plate = model.material("Old yellow zinc lift loops", (.60, .49, .30), .51, .42)

    model.box(folds, (0, 1.522, .015), (2.780, 2.996, .045))
    model.box(rail, (0, .088, -.010), (2.780, .140, .090))
    model.box(rubber, (0, .021, -.021), (2.780, .042, .075))
    model.box(rail, (0, .032, -.068), (2.760, .024, .015))
    rows = 21
    ground = .158
    step = (3.020 - ground) / rows
    for i in range(rows):
        y0 = ground + step * i
        facets = [
            (0, -.029, folds), (.12, -.059, zinc), (.32, -.074, zinc),
            (.78, -.067, zinc), (.93, -.043, zinc), (1, -.029, folds),
        ]
        x_min = -1.385
        x_max = 1.385
        tex_y = .25 if i % 2 else 0
        for (v, depth, _), (w, next_depth, material) in pairwise(facets):
            bottom, top = y0 + v * step, y0 + w * step
            model.quad(material, [(x_max, bottom, depth), (x_min, bottom, depth),
                                  (x_min, top, next_depth), (x_max, top, next_depth)],
                       (0, tex_y + v / 4, 1, tex_y + w / 4))

    for x in (-.397, .397):
        for dx in (-.056, .056):
            model.box(plate, (x + dx, .092, -.062), (.016, .037, .035))
        model.box(plate, (x, .099, -.081), (.117, .016, .020))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="works77-loading-") as temporary:
        folder = Path(temporary)
        steel_textures(folder)
        loading_frame(folder).write(args.output)
        loading_shutter(folder).write(args.output)


if __name__ == "__main__":
    main()
