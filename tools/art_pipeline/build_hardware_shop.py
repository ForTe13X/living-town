"""Build the original HighStreet hardware fixtures and enamel shop sign.

Fixtures use metre coordinates, face -Z, and sit at Y=0. Deck tops match the
existing shop display and stock support coordinates in the Bevy client.
Run with py -3 tools/art_pipeline/build_hardware_shop.py and Pillow installed.
"""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import ROOT, Model


def finishes(folder):
    rng = Random(10_095)
    paint = Image.new("RGB", (128, 128))
    rubber = Image.new("RGB", (128, 128))
    for y in range(128):
        for x in range(128):
            grain = rng.randrange(-6, 7)
            mottling = round(5 * sin(x * 0.091 + y * 0.063) * sin(y * 0.073))
            scuff = 9 if rng.randrange(27) == 0 else 0
            value = 217 + grain + mottling + scuff
            paint.putpixel((x, y), (value - 4, value, value - 1))
            stipple = 133 + 4 * grain + mottling
            rubber.putpixel((x, y), (stipple, stipple + 2, stipple - 1))
    paint.save(folder / "hardware-powder.jpg", quality=94, subsampling=0)
    rubber.save(folder / "hardware-rubber.jpg", quality=90, subsampling=0)

    peg = Image.new("RGB", (256, 232), (185, 191, 168))
    for y in range(peg.height):
        for x in range(peg.width):
            shade = rng.randrange(-5, 6) + round(3 * sin(x * 0.027 + y * 0.044))
            peg.putpixel((x, y), (185 + shade, 191 + shade, 168 + shade))
    pen = ImageDraw.Draw(peg)
    for y in range(10, 226, 16):
        for x in range(10, 251, 16):
            pen.ellipse((x - 3, y - 2, x + 3, y + 4), fill=(218, 219, 193))
            pen.ellipse((x - 2, y - 3, x + 2, y + 2), fill=(48, 56, 48))
    peg.save(folder / "hardware-perforated.jpg", quality=94, subsampling=0)


def fixture(name, folder):
    model = Model(f"highstreet100-hardware-{name}", folder)
    frame = model.material("Petrol enamel on squared steel", (0.11, 0.23, 0.20), 0.61, 0.16,
                           base="hardware-powder.jpg")
    decking = model.material("Worn galvanized surfaces", (0.50, 0.52, 0.46), 0.69, 0.24,
                             base="hardware-powder.jpg")
    rust = model.material("Burnt sienna folded fronts", (0.47, 0.16, 0.065), 0.55, 0.10)
    rubber = model.material("Stippled gray rubber and cabinet recesses", (0.14, 0.15, 0.13), 0.86,
                            base="hardware-rubber.jpg")
    paper = model.material("Cream price ticket", (0.85, 0.74, 0.46), 0.78)
    return model, (frame, decking, rust, rubber, paper)


def deck(model, materials, top, center, width, depth):
    """Place all lips and supports below a signed rectangular stock surface."""
    frame, steel, rust, _, ticket = materials
    slab_width, slab_depth = width + 0.105, depth + 0.07
    front = center - slab_depth / 2
    model.box(steel, (0, top - 0.013, center), (slab_width, 0.026, slab_depth))
    model.box(frame, (0, top - 0.036, center + slab_depth / 2 - 0.018),
              (slab_width, 0.035, 0.036))
    model.box(rust, (0, top - 0.033, front - 0.009), (slab_width, 0.054, 0.018))
    for x in (-0.24, 0.24):
        model.box(ticket, (x, top - 0.035, front - 0.020), (0.12, 0.023, 0.004))


def feet(model, materials, z_min, z_max, height):
    frame, steel, _, rubber, _ = materials
    for x in (-0.435, 0.435):
        for z in (z_min, z_max):
            model.box(rubber, (x, 0.016, z), (0.086, 0.032, 0.093))
            model.box(frame, (x, height / 2, z), (0.056, height - 0.030, 0.058))
            model.box(steel, (x, 0.044, z), (0.068, 0.033, 0.067))


def labeled_drawers(model, materials, y, z, widths):
    _, steel, rust, rubber, ticket = materials
    edge = -sum(widths) / 2
    for width in widths:
        x = edge + width / 2
        edge += width
        model.box(rubber, (x, y, z), (width - 0.006, 0.130, 0.036))
        model.box(rust, (x, y, z - 0.022), (width - 0.028, 0.109, 0.016))
        model.box(steel, (x, y + 0.023, z - 0.034), (0.107, 0.013, 0.024))
        model.box(ticket, (x, y - 0.022, z - 0.032), (0.082, 0.023, 0.004))


def face(model, material, y, width, height, z):
    """Map a board or graphic so it reads from the customer side of the bay."""
    left, right = -width / 2, width / 2
    foot, head = y - height / 2, y + height / 2
    model.quad(material, [(right, foot, z), (left, foot, z),
                          (left, head, z), (right, head, z)])


def pier(folder):
    model, materials = fixture("pier", folder)
    frame, steel, _, _, paper = materials
    feet(model, materials, -0.225, 0.247, 1.43)
    board = model.material("Perforated olive-gray sheet", (0.79, 0.82, 0.74), 0.79,
                           base="hardware-perforated.jpg")
    model.box(frame, (0, 0.755, 0.265), (0.842, 1.28, 0.044))
    face(model, board, 0.772, 0.798, 1.190, 0.241)
    model.box(steel, (0, 1.414, 0.218), (0.916, 0.039, 0.135))
    model.box(paper, (0, 1.327, 0.225), (0.269, 0.054, 0.030))
    for height in (0.310, 0.610, 0.910):
        deck(model, materials, height, -0.055, 0.70, 0.245)
    labeled_drawers(model, materials, 0.128, -0.104, (0.265, 0.265, 0.265))
    return model


def bench(folder):
    model, materials = fixture("bench", folder)
    frame, steel, _, _, _ = materials
    feet(model, materials, -0.274, 0.283, 0.741)
    for x in (-0.435, 0.435):
        model.box(steel, (x, 0.607, 0), (0.060, 0.063, 0.613))
    model.box(frame, (0, 0.369, 0.234), (0.838, 0.515, 0.060))
    deck(model, materials, 0.331, -0.044, 0.70, 0.245)
    deck(model, materials, 0.766, 0.0, 0.73, 0.350)
    labeled_drawers(model, materials, 0.119, -0.129, (0.385, 0.385))
    return model


def cabinet(folder):
    model, materials = fixture("cabinet", folder)
    frame, steel, _, rubber, _ = materials
    feet(model, materials, -0.275, 0.248, 0.801)
    model.box(frame, (0, 0.421, 0.219), (0.834, 0.719, 0.060))
    model.box(rubber, (0, 0.433, -0.212), (0.813, 0.638, 0.053))
    for y in (0.225, 0.433, 0.642):
        labeled_drawers(model, materials, y, -0.251, (0.265, 0.265, 0.265))
    model.box(steel, (0, 0.805, 0.030), (0.918, 0.020, 0.616))
    deck(model, materials, 0.824, -0.065, 0.676, 0.430)
    return model


def counter(folder):
    model, materials = fixture("counter", folder)
    frame, steel, rust, rubber, paper = materials
    feet(model, materials, -0.311, 0.311, 0.853)
    model.box(frame, (0, 0.468, -0.315), (0.837, 0.764, 0.053))
    model.box(rubber, (0, 0.183, -0.346), (0.827, 0.096, 0.031))
    for x in (-0.268, 0.268):
        model.box(rust, (x, 0.523, -0.351), (0.222, 0.400, 0.025))
    model.box(paper, (0, 0.625, -0.365), (0.198, 0.057, 0.015))
    model.box(steel, (0, 0.868, 0), (0.969, 0.044, 0.788))
    # The closed register and slip holder are wholly left of the stock support.
    model.box(rubber, (-0.252, 0.915, 0.025), (0.311, 0.050, 0.261))
    model.box(frame, (-0.257, 0.978, 0.085), (0.257, 0.118, 0.184))
    model.box(rubber, (-0.258, 1.038, 0.043), (0.206, 0.039, 0.103))
    model.box(paper, (-0.262, 0.985, -0.014), (0.087, 0.011, 0.039))
    return model


def sign(folder):
    ink, ivory, border = (86, 34, 25), (242, 226, 177), (216, 142, 68)
    image = Image.new("RGB", (512, 176), ink)
    pen = ImageDraw.Draw(image)
    pen.rounded_rectangle((8, 8, 504, 168), radius=13, outline=border, width=4)
    pen.line((133, 28, 133, 147), fill=border, width=3)
    pen.ellipse((35, 49, 108, 122), outline=border, width=4)
    pen.polygon([(54, 106), (75, 77), (74, 65), (81, 56), (80, 70), (90, 77),
                 (102, 72), (96, 87), (84, 91), (64, 114)], fill=ivory)
    pen.text((151, 37), "HARDWARE", font=ImageFont.load_default(size=55), fill=ivory, stroke_width=1)
    pen.text((154, 110), "FIXINGS / HAND TOOLS", font=ImageFont.load_default(size=23), fill=border)
    finish = "hardware-shop-sign.jpg"
    image.save(folder / finish, quality=94, subsampling=0)
    model = Model("highstreet100-hardware-sign", folder)
    body = model.material("Folded oxide enamel sign frame", (0.38, 0.13, 0.064), 0.57, 0.25)
    border = model.material("Dulled brass binding", (0.51, 0.37, 0.17), 0.52, 0.3)
    print_ink = model.material("Original hardware trade graphic", (1, 1, 1), 0.58, base=finish)
    model.box(body, (0, 0.183, 0), (0.976, 0.366, 0.056))
    model.box(border, (0, 0.183, -0.027), (0.963, 0.345, 0.014))
    face(model, print_ink, 0.183, 0.943, 0.329, -0.035)
    return model


def measure(model):
    points = [v[0] for panels in model.faces.values() for panel in panels for v in panel]
    bounds = [(min(axis), max(axis)) for axis in zip(*points, strict=True)]
    assert -0.5 < bounds[0][0] < bounds[0][1] < 0.5
    assert -0.5 < bounds[2][0] < bounds[2][1] < 0.5
    assert abs(bounds[1][0]) < 1e-7
    print(model.name, ", ".join(f"{lo:.3f}..{hi:.3f}" for lo, hi in bounds))


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temporary:
        folder = Path(temporary)
        finishes(folder)
        for build in (pier, bench, cabinet, counter, sign):
            model = build(folder)
            measure(model)
            model.write(output)


if __name__ == "__main__":
    main()
