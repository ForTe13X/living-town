"""Single sellable wares, clothbound handbooks and protective cartons for shop displays."""

from math import cos, sin, tau
from random import Random

from build_court_props import Model
from PIL import Image, ImageDraw, ImageFont
from pottery_wares import vessel

# Contrasting slip families used throughout one independently designed shop.
GLAZES = {
    "cobalt": ((56, 89, 154), (231, 223, 186), (27, 62, 121)),
    "vermilion": ((176, 60, 42), (246, 209, 126), (123, 43, 42)),
    "buttermilk": ((232, 212, 150), (51, 106, 102), (189, 161, 108)),
}


def glaze(folder, name, colours):
    base, slip, pool = colours
    rng = Random(40671)
    im = Image.new("RGB", (384, 192))
    pixels = im.load()
    for y in range(im.height):
        v = y / im.height
        for x in range(im.width):
            u = x / im.width
            wash = (
                1 + sin(tau * (u * 6.0 + v * 0.51)) * cos(tau * (u * 2.0 - v))
            ) * 0.16
            fleck = rng.uniform(-3, 3)
            pixels[x, y] = tuple(
                round(a * (1 - wash) + b * wash + fleck) for a, b in zip(base, pool)
            )
    brush = ImageDraw.Draw(im)
    brush.line((0, 40, 383, 40), fill=slip, width=3)
    brush.line((0, 48, 383, 48), fill=slip, width=1)
    for x in range(-24, 395, 48):
        # A broken wheat motif has a readable large mass between the two fine bands.
        brush.arc((x, 56, x + 40, 132), 36, 113, fill=slip, width=4)
        brush.ellipse((x + 7, 94, x + 16, 106), fill=slip)
        brush.ellipse((x + 17, 98, x + 30, 105), fill=slip)
    brush.line((0, 150, 383, 150), fill=slip, width=4)
    im.save(folder / (name + ".jpg"), quality=96)


def book_cover(folder, key, colours, title):
    paper, ink, foil = colours
    pic = Image.new("RGB", (256, 352), paper)
    pen = ImageDraw.Draw(pic)
    for x in range(0, 256, 3):
        pen.line((x, 0, x, 351), fill=tuple(max(c - 4, 0) for c in paper))
    pen.rectangle((14, 16, 242, 337), outline=foil, width=4)
    pen.rectangle((20, 22, 236, 331), outline=foil, width=1)
    pen.text(
        (128, 46),
        "WILLOW   KILN",
        anchor="mt",
        font=ImageFont.load_default(20),
        fill=foil,
    )
    # A frontispiece of a turned bowl and stylized throwing grooves.
    pen.pieslice((54, 117, 200, 213), 0, 180, fill=ink)
    pen.ellipse((54, 144, 200, 166), outline=foil, width=5)
    pen.line((107, 210, 149, 210), fill=foil, width=5)
    pen.text((128, 247), title, anchor="mt", font=ImageFont.load_default(28), fill=foil)
    pen.text(
        (128, 292),
        "STUDIO LIBRARY",
        anchor="mt",
        font=ImageFont.load_default(13),
        fill=foil,
    )
    pic.save(folder / (key + ".jpg"), quality=97)


def printed_face(m, mat, width, bottom, top, z):
    half = width / 2
    m.quad(
        mat, [(half, bottom, z), (-half, bottom, z), (-half, top, z), (half, top, z)]
    )


def handbook(folder, key, colours, title):
    book_cover(folder, key, colours, title)
    m = Model("pottery-display64-book-" + key, folder)
    base = m.material("Cloth wrapped boards", tuple(c / 255 for c in colours[0]), 0.8)
    leaf = m.material("Deckled paper edges", (0.82, 0.75, 0.56), 0.83)
    foil = m.material("Foil stamped cover", (0.70, 0.54, 0.22), 0.46, 0.15)
    cover = m.material("Printed studio edition", (1, 1, 1), 0.74, base=key + ".jpg")
    m.box(leaf, (0, 0.141, 0.004), (0.207, 0.266, 0.055))
    for z in [-0.032, 0.035]:
        m.box(base, (0, 0.141, z), (0.218, 0.282, 0.009))
    m.box(base, (0.105, 0.141, 0.002), (0.014, 0.282, 0.068))
    for y in [0.042, 0.063, 0.224, 0.241]:
        m.box(foil, (0.111, y, 0.002), (0.006, 0.005, 0.058))
    printed_face(m, cover, 0.208, 0.009, 0.273, -0.037)
    return m


def carton(folder):
    """Open-front folded chipboard caddy. One genuine item nests inside each returned caddy."""
    m = Model("pottery-display64-carton", folder)
    board = m.material("Undyed chipboard", (0.71, 0.48, 0.27), 0.85)
    label = m.material("Warm ivory litho wrap", (0.93, 0.82, 0.60), 0.71)
    dark = m.material("Bottle green stripe", (0.024, 0.165, 0.155), 0.61)
    ochre = m.material("Oxide stamp", (0.55, 0.16, 0.068), 0.72)
    m.box(board, (0, 0.012, 0.002), (0.292, 0.024, 0.277))
    m.box(label, (0, 0.123, 0.135), (0.29, 0.225, 0.015))
    for sign in [-1, 1]:
        x = 0.139 * sign
        m.box(board, (x, 0.051, 0.002), (0.012, 0.081, 0.270))
        m.box(label, (x, 0.139, 0.092), (0.011, 0.148, 0.077))
    m.box(label, (0, 0.043, -0.136), (0.291, 0.063, 0.012))
    m.box(dark, (0, 0.021, -0.144), (0.289, 0.015, 0.005))
    m.box(ochre, (0.076, 0.051, -0.145), (0.071, 0.010, 0.004))
    for x in [-0.092, -0.071, -0.05]:
        m.box(dark, (x, 0.054, -0.145), (0.009, 0.018, 0.004))
    # The open space faces the aisle; only the actual separately mounted product fills it.
    return m


def plate_rest(folder):
    m = Model("pottery-display64-plate-rest", folder)
    stand = m.material("Ebonized plate easel", (0.094, 0.068, 0.038), 0.49)
    brass = m.material("Brass retaining pins", (0.63, 0.49, 0.24), 0.37, 0.49)
    m.box(stand, (0, 0.012, 0.011), (0.189, 0.024, 0.157))
    m.box(stand, (0, 0.070, 0.062), (0.058, 0.126, 0.022))
    for x in [-0.074, 0.074]:
        m.box(brass, (x, 0.032, -0.061), (0.013, 0.042, 0.015))
    return m


def sale_models(folder):
    for name, colours in GLAZES.items():
        glaze(folder, name, colours)
        for shape in ("mug", "bowl", "jug", "plate"):
            m = vessel(folder, shape, name, cylindrical_glaze=True)
            m.name = "pottery-display64-" + shape + "-" + name
            yield m
    for key, tones, title in [
        ("kiln", ((48, 87, 91), (148, 177, 147), (245, 222, 145)), "THE KILN"),
        ("slip", ((136, 64, 55), (226, 155, 97), (248, 223, 161)), "SLIPWARE"),
        ("form", ((203, 184, 131), (79, 104, 119), (53, 63, 70)), "FORM"),
    ]:
        yield handbook(folder, key, tones, title)
    yield carton(folder)
    yield plate_rest(folder)
