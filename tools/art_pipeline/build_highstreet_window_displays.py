"""Build the two original HighStreet window displays from procedural stock fittings.

The fixture square is centred at the origin on Y=0. Browse from negative Z.
The furniture excludes loose stock. Its guaranteed open placement areas are:

    Market stall:     Y=0.737, X=-0.342..0.342, Z=-0.285..0.185.
    Writing cabinet:  Y=0.824, X=-0.338..0.338, Z=-0.280..0.150.

Regenerate with Python and Pillow:
    py -3 tools/art_pipeline/build_highstreet_window_displays.py
"""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_tract_shops import bar_pull, finish_maps, metal, upright_panel, wood


def painted_edges(folder):
    """A cream shopfitting edge with grit, rubbed corners, and exposed timber."""
    rng = Random(71542)
    image = Image.new("RGB", (320, 128))
    pixels = image.load()
    for y in range(image.height):
        for x in range(image.width):
            grain = round(3 * sin(y / 3 + sin(x / 22)) + rng.uniform(-3, 3))
            pixels[x, y] = (235 + grain, 218 + grain, 174 + grain)
    draw = ImageDraw.Draw(image)
    for y in (1, 124):
        for _ in range(25):
            x = rng.randrange(0, 309)
            length = rng.randrange(3, 16)
            draw.line((x, y, x + length, y + rng.randrange(1, 4)),
                      fill=(158, 133, 91), width=rng.randrange(1, 4))
    for _ in range(28):
        x, y = rng.randrange(0, 310), rng.choice((8, 13, 115, 120))
        draw.line((x, y, x + rng.randrange(3, 12), y + 1), fill=(192, 164, 120))
    image.save(folder / "worn-cream.jpg", quality=92, subsampling=0)


def printed_fascias(folder):
    market = Image.new("RGB", (480, 160), (227, 211, 160))
    draw = ImageDraw.Draw(market)
    green = (39, 76, 53)
    draw.rounded_rectangle((7, 7, 472, 152), radius=18, fill=green,
                           outline=(169, 133, 77), width=4)
    draw.rounded_rectangle((15, 15, 464, 144), radius=12,
                           outline=(229, 206, 148), width=2)
    for xx in (58, 423):
        draw.ellipse((xx - 13, 55, xx + 13, 85), fill=(213, 156, 88))
        draw.arc((xx - 17, 37, xx + 10, 67), start=230, end=328,
                 fill=(229, 206, 148), width=6)
    draw.text((240, 63), "MARKET", anchor="mm", font=ImageFont.load_default(size=58),
              fill=(241, 223, 173))
    draw.text((240, 115), "LOCAL PRODUCE", anchor="mm",
              font=ImageFont.load_default(size=24), fill=(229, 206, 148))
    market.save(folder / "market-fascia.jpg", quality=93, subsampling=0)

    cabinet = Image.new("RGB", (512, 132), (53, 76, 92))
    draw = ImageDraw.Draw(cabinet)
    gold = (203, 156, 87)
    ivory = (242, 222, 171)
    draw.rounded_rectangle((4, 4, 507, 127), radius=14, outline=gold, width=5)
    draw.rounded_rectangle((14, 13, 496, 117), radius=8, outline=(140, 132, 92), width=2)
    for xx in (37, 476):
        draw.ellipse((xx - 6, 59, xx + 6, 71), fill=gold)
    draw.text((256, 56), "PAPER & INK", anchor="mm",
              font=ImageFont.load_default(size=52), fill=ivory)
    draw.text((256, 98), "WRITING SUPPLIES", anchor="mm",
              font=ImageFont.load_default(size=20), fill=gold)
    cabinet.save(folder / "paper-fascia.jpg", quality=94, subsampling=0)

    # The opaque smoked-glass face uses roughness and a restrained reflected streak.
    glass = Image.new("RGB", (256, 128))
    pixels = glass.load()
    for y in range(glass.height):
        for x in range(glass.width):
            edge = min(x, 255 - x, y, 127 - y)
            stripe = max(0, 14 - abs(x - y * 1.8 - 20))
            thin_stripe = 5 if abs(x - y * 1.8 + 13) < 3 else 0
            glow = round(13 * (1 - y / 128)) + int(stripe) + thin_stripe + min(edge, 8)
            pixels[x, y] = (39 + glow, 60 + glow, 76 + glow)
    glass.save(folder / "smoked-glass.jpg", quality=93, subsampling=0)


def tapered_section(model, mat, x, z, foot, top, bottom_size, top_size):
    """A horizontal rectangular section with four sloped faces and solid caps."""
    def corners(y, size):
        w, d = (dimension / 2 for dimension in size)
        return [(x-w, y, z+d), (x+w, y, z+d), (x+w, y, z-d), (x-w, y, z-d)]

    low = corners(foot, bottom_size)
    high = corners(top, top_size)
    for index in range(4):
        nxt = (index + 1) % 4
        model.quad(mat, (low[index], low[nxt], high[nxt], high[index]))
    model.quad(mat, high)
    model.quad(mat, list(reversed(low)))


def market_stall(folder):
    m = Model("highstreet71-market-stall", folder)
    green = m.material("Weathered leaf-green shop paint", (0.24, 0.40, 0.235), 0.78,
                       base="enamel.jpg", arm="enamel-arm.jpg")
    shadow = m.material("Deep green crate cradle", (0.075, 0.16, 0.105), 0.83)
    cream = m.material("Worn cream enamel edge", (1, 1, 1), 0.78, base="worn-cream.jpg")
    pine = wood(m, "Waxed pine stock deck", (0.82, 0.60, 0.34))
    strap = m.material("Rubbed green-black brackets", (0.16, 0.21, 0.14), 0.7, 0.3)
    pin = metal(m, "Yellow zinc pins", (0.67, 0.54, 0.31))
    label = m.material("Printed market fascia", (1, 1, 1), 0.8, base="market-fascia.jpg")

    for x in (-0.356, 0.356):
        for z in (-0.257, 0.276):
            tapered_section(m, strap, x, z, 0, 0.049, (0.118, 0.106), (0.090, 0.085))
            tapered_section(m, green, x, z, 0.048, 0.686, (0.073, 0.068), (0.101, 0.091))
            m.box(cream, (x, 0.145, z), (0.082, 0.032, 0.079))
        m.box(shadow, (x, 0.570, 0.010), (0.057, 0.114, 0.606))
        m.box(green, (x, 0.201, 0.010), (0.064, 0.059, 0.589))

    # Recessed transverse lower braces show through from the stock side.
    m.box(shadow, (0, 0.182, 0.038), (0.730, 0.056, 0.414))
    for z in (-0.123, -0.043, 0.037, 0.117, 0.197):
        m.box(pine, (0, 0.216, z), (0.676, 0.024, 0.071))
    for x in (-0.290, 0.290):
        m.box(green, (x, 0.442, 0.020), (0.138, 0.291, 0.364))
        rod(m, strap, (x, 0.314, -0.166), (x, 0.490, -0.162), 0.013, 0.013, 8)
    for x in (-0.220, -0.110, 0.0, 0.110, 0.220):
        m.box(green, (x, 0.517, 0.283), (0.102, 0.298, 0.035))
    m.box(shadow, (0, 0.566, -0.276), (0.773, 0.102, 0.038))
    m.box(green, (0, 0.598, -0.304), (0.786, 0.103, 0.032))
    for x in (-0.329, 0.329):
        m.box(strap, (x, 0.602, -0.324), (0.064, 0.076, 0.013))
        for y in (0.575, 0.627):
            rod(m, pin, (x, y, -0.331), (x, y, -0.338), 0.008, 0.008, 8)

    # The rim surrounds the clear, continuous 0.737 m support top.
    tapered_section(m, shadow, 0, -0.035, 0.650, 0.683, (0.762, 0.562), (0.855, 0.661))
    m.box(green, (0, 0.688, -0.030), (0.862, 0.025, 0.676))
    m.box(pine, (0, 0.717, -0.050), (0.751, 0.040, 0.533))
    m.box(green, (0, 0.732, -0.337), (0.858, 0.064, 0.041))
    m.box(cream, (0, 0.744, -0.359), (0.829, 0.028, 0.011))
    for x in (-0.397, 0.397):
        m.box(green, (x, 0.758, -0.028), (0.076, 0.120, 0.614))
        m.box(cream, (x, 0.823, -0.021), (0.077, 0.020, 0.598))
        m.box(cream, (x, 0.772, -0.331), (0.078, 0.043, 0.024))
    m.box(green, (0, 0.784, 0.252), (0.785, 0.136, 0.061))
    m.box(cream, (0, 0.852, 0.254), (0.801, 0.027, 0.071))

    for x in (-0.257, 0.257):
        m.box(shadow, (x, 0.903, 0.274), (0.044, 0.173, 0.048))
    m.box(green, (0, 0.953, 0.271), (0.594, 0.168, 0.047))
    m.box(cream, (0, 1.041, 0.271), (0.614, 0.022, 0.060))
    upright_panel(m, label, 0, 0.955, 0.560, 0.144, 0.246)
    # Through the shop window the exterior sees the same sign right way around.
    m.quad(label, [(-0.280, 0.883, 0.296), (0.280, 0.883, 0.296),
                   (0.280, 1.027, 0.296), (-0.280, 1.027, 0.296)])
    return m


def writing_cabinet(folder):
    m = Model("highstreet71-writing-cabinet", folder)
    walnut = wood(m, "Polished grained walnut", (0.64, 0.44, 0.27))
    writing = wood(m, "Honey walnut writing surface", (0.75, 0.55, 0.34))
    ink = m.material("Writing cabinet slate enamel", (0.17, 0.27, 0.38), 0.77,
                     base="enamel.jpg", arm="enamel-arm.jpg")
    dark = m.material("Deep ink-blue lining", (0.063, 0.103, 0.152), 0.81)
    brass = metal(m, "Brushed brass fittings", (0.73, 0.52, 0.28))
    glass = m.material("Smoked glass drawer panels", (1, 1, 1), 0.22,
                       base="smoked-glass.jpg")
    label = m.material("Writing supply enamel sign", (1, 1, 1), 0.71, base="paper-fascia.jpg")

    for x in (-0.346, 0.346):
        for z in (-0.260, 0.251):
            tapered_section(m, brass, x, z, 0, 0.035, (0.118, 0.118), (0.096, 0.095))
            tapered_section(m, walnut, x, z, 0.034, 0.260, (0.080, 0.081), (0.109, 0.111))
            m.box(brass, (x, 0.087, z), (0.092, 0.026, 0.092))

    tapered_section(m, dark, 0, -0.012, 0.128, 0.179, (0.755, 0.528), (0.806, 0.590))
    m.box(ink, (0, 0.450, 0.004), (0.756, 0.544, 0.539))
    for x, side in ((-0.393, -0.424), (0.393, 0.424)):
        m.box(walnut, (x, 0.469, -0.012), (0.067, 0.552, 0.604))
        m.box(ink, (side, 0.426, -0.003),
              (0.014, 0.388, 0.433))
        m.box(brass, (side, 0.231, -0.004),
              (0.015, 0.018, 0.441))
        m.box(brass, (side, 0.630, -0.004),
              (0.015, 0.018, 0.441))
    m.box(walnut, (0, 0.251, -0.280), (0.766, 0.106, 0.049))
    m.box(walnut, (0, 0.603, -0.280), (0.766, 0.157, 0.047))
    for x in (-0.186, 0.186):
        m.box(dark, (x, 0.412, -0.293), (0.351, 0.220, 0.035))
        m.box(brass, (x, 0.412, -0.314), (0.322, 0.174, 0.019))
        upright_panel(m, glass, x, 0.412, 0.302, 0.153, -0.324)
        bar_pull(m, brass, x, 0.493, -0.343, 0.091)
        m.box(ink, (x, 0.594, -0.306), (0.348, 0.103, 0.027))
        bar_pull(m, brass, x, 0.581, -0.335, 0.101)

    # Two details on the window-facing back keep the rear from reading as an empty box.
    m.box(walnut, (0, 0.441, 0.291), (0.771, 0.526, 0.036))
    m.box(ink, (0, 0.488, 0.313), (0.594, 0.283, 0.022))
    m.box(brass, (0, 0.357, 0.326), (0.572, 0.025, 0.013))
    m.quad(label, [(-0.276, 0.428, 0.328), (0.276, 0.428, 0.328),
                   (0.276, 0.578, 0.328), (-0.276, 0.578, 0.328)])

    # This bevel and wear strip stop below the continuous, signed writing deck.
    tapered_section(m, walnut, 0, -0.035, 0.724, 0.789, (0.787, 0.602), (0.861, 0.668))
    m.box(brass, (0, 0.783, -0.371), (0.819, 0.018, 0.010))
    m.box(writing, (0, 0.806, -0.034), (0.867, 0.036, 0.667))

    # Solid-body paper pockets angle back into the space behind the live stock deck.
    m.box(dark, (0, 0.821, 0.268), (0.735, 0.064, 0.220))
    tapered_section(m, walnut, 0, 0.299, 0.852, 0.964, (0.742, 0.132), (0.713, 0.099))
    m.box(ink, (0, 0.881, 0.201), (0.702, 0.074, 0.038))
    for x in (-0.354, -0.118, 0.118, 0.354):
        tapered_section(m, walnut, x, 0.274, 0.851, 0.938, (0.035, 0.195), (0.030, 0.120))
    m.box(brass, (0, 0.921, 0.185), (0.728, 0.015, 0.018))
    m.box(writing, (0, 0.969, 0.302), (0.746, 0.021, 0.075))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as folder:
        textures = Path(folder)
        finish_maps(textures)
        painted_edges(textures)
        printed_fascias(textures)
        for make in (market_stall, writing_cabinet):
            make(textures).write(output)


if __name__ == "__main__":
    main()
