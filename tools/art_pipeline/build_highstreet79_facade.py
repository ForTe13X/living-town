"""Build two original facade inserts for one-metre HighStreet wall cells.

Each origin lies at the rough opening centre on the exterior wall plane.
Assets use +Y up and -Z facing the street. Default apertures are .89 x 1.10 m
for the upper sash and .90 x 1.56 m for the shop frame. Both use runtime
glazing. The shop frame leaves .792 m of width clear below its transom.
Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_highstreet79_facade.py
"""

from argparse import ArgumentParser
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT


def texture_inputs(folder):
    rng = Random(190879)
    colors = {
        "limestone": ((164, 144, 111), (448, 230)),
        "cream-paint": ((185, 174, 139), (384, 176)),
        "shop-enamel": ((50, 80, 72), (384, 224)),
    }
    for name, (base, size) in colors.items():
        image = Image.new("RGB", size)
        width, height = size
        pixels = image.load()
        for y in range(height):
            for x in range(width):
                noise = rng.randrange(-4, 5)
                if name == "limestone":
                    value = 7 * cos(x / 67 + sin(y / 31)) + 5 * sin((x + 3 * y) / 54)
                elif name == "cream-paint":
                    value = 5 * sin(x / 47 + y / 67) + 3 * cos(y / 2.4 + sin(x / 27))
                else:
                    value = 5 * cos(x / 49 - y / 27) + 2 * sin((x + y) / 11)
                pixels[x, y] = tuple(round(channel + value + noise) for channel in base)
        draw = ImageDraw.Draw(image)
        if name == "limestone":
            for _ in range(2100):
                x, y = rng.randrange(width), rng.randrange(height)
                pit = rng.randrange(6, 26)
                draw.point((x, y), fill=tuple(max(0, c - pit) for c in pixels[x, y]))
            for x in (21, 64, 149, 287, 352, 432):
                for y in range(rng.randrange(13, 33)):
                    yy = height - y - 1
                    dx = x + (y // 8)
                    shade = round(14 / (1 + y / 21))
                    draw.point((dx, yy), fill=tuple(c - shade for c in pixels[dx, yy]))
        if name in ("cream-paint", "shop-enamel"):
            for _ in range(230):
                x, y = rng.randrange(width), rng.randrange(height)
                shade = rng.randrange(5, 20)
                color = tuple(c - shade for c in pixels[x, y])
                draw.line((x, y, min(x + rng.randrange(1, 9), width - 1), y), fill=color)
        image.save(folder / f"{name}.jpg", quality=92, subsampling=0)


def extrude_sill(model, mat, x, outline):
    """Sweep a drip-edge section across the opening and fit its closed ends."""
    for i, (y, z) in enumerate(outline):
        yy, zz = outline[(i + 1) % len(outline)]
        model.quad(mat, [(x, y, z), (-x, y, z), (-x, yy, zz), (x, yy, zz)])
    for side in (-x, x):
        origin = tuple(sum(values) / len(outline) for values in zip(*outline))
        centre = (side, *origin)
        for i in range(0, len(outline), 2):
            edge = [(side, *outline[(i + j) % len(outline)]) for j in range(3)]
            model.quad(mat, [centre, *(edge if side > 0 else edge[::-1])])


def upper_lintel(model, mortar, stone, cut):
    model.box(mortar, (0, .603, -.012), (.941, .110, .039))
    edges = [-.485, -.352, -.209, -.067, .067, .209, .352, .485]
    for i, (left, right) in enumerate(zip(edges, edges[1:])):
        width = right - left
        position = (left + right) / 2
        bevel = abs(position) / .485 * .015
        key = i == 3
        z = -.105 if key else -.083
        bottom = (.545 if key else .549) - bevel
        top = (.684 if key else .666) - bevel
        offset = .011 if i < 3 else -.011 if i > 3 else 0
        shift = 0.003 if key else 0.005
        face = [(right - shift, bottom, z), (left + shift, bottom, z),
                (left + offset + shift, top, z), (right + offset - shift, top, z)]
        rear = [(x, y, .015) for x, y, _ in face]
        texture_left = (.485 - position) * .62
        model.quad(stone, face, (texture_left, .10, texture_left + width * 1.9, .88))
        model.quad(cut, rear[::-1])
        for k in range(4):
            j = (k + 1) % 4
            model.quad(cut, [face[j], face[k], rear[k], rear[j]])


def upper_sash(folder):
    model = Model("highstreet79-upper-sash", folder)
    stone = model.material("Pitted warm limestone nosing", (1, 1, 1), .83, base="limestone.jpg")
    stone_cut = model.material("Cut stone returns", (.405, .337, .242), .90)
    mortar = model.material("Recessed weathered lime mortar", (.25, .224, .175), .92)
    paint = model.material("Aged bone paint on timber", (1, 1, 1), .68, base="cream-paint.jpg")
    finish = model.material("Shadowed wooden sash binding", (.26, .252, .19), .70)
    gasket = model.material("Dark glazing bedding", (.125, .133, .123), .83)
    brass = model.material("Quiet brass sash pulls", (.61, .45, .24), .46, .55)
    extrude_sill(model, stone, .500, [
        (-.631, .082), (-.631, -.080), (-.611, -.117),
        (-.568, -.138), (-.544, -.110), (-.537, .093),
    ])
    model.box(stone_cut, (0, -.620, -.102), (.925, .010, .015))
    upper_lintel(model, mortar, stone, stone_cut)

    for sign in (-1, 1):
        x = sign * .418
        model.box(stone, (x, 0, .035), (.054, 1.101, .143))
        for y, length in ((-.380, .168), (-.062, .173), (.268, .172)):
            model.box(stone, (sign * .460, y, -.013), (.065, length, .032))
        model.box(finish, (sign * .381, 0, .069), (.033, 1.067, .070))
        model.box(paint, (sign * .374, .001, .038), (.038, 1.058, .053))
        model.box(gasket, (sign * .351, .001, .047), (.010, 1.000, .023))
        for y in (-.402, .399):
            model.box(brass, (sign * .368, y, .009), (.013, .054, .012))

    for y in (-.515, .514):
        model.box(paint, (0, y, .037), (.735, .049, .056))
        model.box(finish, (0, y, .074), (.744, .058, .028))
    model.box(paint, (0, 0, .027), (.746, .054, .068))
    model.box(finish, (0, -.016, .061), (.729, .031, .040))
    for y in (-.267, .268):
        model.box(paint, (0, y, .030), (.025, .475, .047))
    for x in (-.088, .088):
        model.box(brass, (x, -.043, .062), (.056, .012, .018))

    return model


def shop_frame(folder):
    model = Model("highstreet79-shop-frame", folder)
    enamel = model.material("Oxidized deep green shop enamel", (1, 1, 1), .59, .12,
                            base="shop-enamel.jpg")
    bronze = model.material("Worn dark bronze sash channels", (.245, .204, .138), .51, .55)
    yellow = model.material("Subtle brass bead, screws and sill edge", (.57, .432, .239), .46, .52)
    iron = model.material("Dull black shop glass gasket", (.086, .104, .094), .84)
    apron = model.material("Painted apron edge", (.083, .151, .131), .77)
    for sign in (-1, 1):
        model.box(apron, (sign * .459, .015, .004), (.080, 1.639, .110))
        model.box(enamel, (sign * .443, .001, -.047), (.061, 1.578, .056))
        model.box(bronze, (sign * .418, -.013, .026), (.044, 1.535, .148))
        model.box(yellow, (sign * .408, -.021, -.050), (.018, 1.499, .019))
        for y in (-.733, -.549, -.206, .34, .731):
            model.box(yellow, (sign * .448, y, -.076), (.012, .011, .009))
        model.box(iron, (sign * .4005, -.024, .046), (.009, 1.512, .040))
        for y in (-.731, .725):
            model.box(enamel, (sign * .454, y, -.070), (.055, .080, .026))

    extrude_sill(model, enamel, .491, [
        (-.838, .097), (-.838, -.100), (-.824, -.137),
        (-.793, -.139), (-.781, -.118), (-.779, .097),
    ])
    model.box(yellow, (0, -.803, -.137), (.966, .015, .011))
    model.box(apron, (0, .779, -.010), (.978, .085, .170))
    model.box(enamel, (0, .783, -.065), (.952, .041, .085))
    model.box(yellow, (0, .761, -.064), (.908, .011, .067))
    for x in (-.273, 0, .273):
        model.box(enamel, (x, .600, .026), (.025, .307, .048))
        model.box(bronze, (x, .600, .002), (.013, .307, .015))
    model.box(enamel, (0, .420, .008), (.841, .046, .100))
    model.box(bronze, (0, .416, -.039), (.821, .025, .025))
    model.box(yellow, (0, .432, -.052), (.807, .009, .009))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="highstreet79-facade-") as temporary:
        folder = Path(temporary)
        texture_inputs(folder)
        upper_sash(folder).write(args.output)
        shop_frame(folder).write(args.output)


if __name__ == "__main__":
    main()
