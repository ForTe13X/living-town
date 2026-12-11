"""Build original living-room wall displays and small decorative tabletop groups."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_focal_furniture import slab
from build_gallery_fittings import rod
from build_houseplants import leaf
from build_parlor_seating import circle_part, rounded


def substrate(size, base, seed, variation):
    rng = Random(seed)
    image = Image.new("RGB", size)
    pixels = []
    for y in range(size[1]):
        for x in range(size[0]):
            grain = 2 * sin(x / 17 + y / 4) + rng.randrange(-4, 5) + variation(x, y)
            pixels.append(tuple(max(0, min(255, round(c + grain))) for c in base))
    image.putdata(pixels)
    return image


def leaf_print(draw, start, end, width, color, vein):
    x0, y0 = start
    x1, y1 = end
    length = ((x1 - x0) ** 2 + (y1 - y0) ** 2) ** 0.5
    side_x, side_y = (y1 - y0) / length, (x0 - x1) / length

    def sample(t, side):
        spread = width * sin(pi * t) ** 0.85
        return (x0 + (x1 - x0) * t + side_x * spread * side,
                y0 + (y1 - y0) * t + side_y * spread * side)

    sides = [sample(i / 12, 1) for i in range(13)]
    sides += [sample(i / 12, -1) for i in range(12, -1, -1)]
    draw.polygon(sides, fill=color)
    draw.line([start, end], fill=vein, width=2)
    for t in (.24, .42, .60, .74):
        for side in (-1, 1):
            draw.line([sample(t, 0), sample(t + .12, side * .83)], fill=vein, width=1)


def botanical(folder):
    image = substrate((420, 420), (209, 189, 150), 124, lambda x, y: 2 * cos(y / 7))
    draw = ImageDraw.Draw(image)
    draw.rectangle((12, 12, 407, 407), outline=(158, 141, 107), width=2)
    draw.rectangle((24, 24, 395, 395), outline=(179, 159, 117), width=1)
    vein = (143, 153, 105)
    for start, end, width, color in [
        ((211, 331), (100, 248), 30, (65, 92, 66)),
        ((228, 305), (342, 228), 24, (96, 108, 60)),
        ((226, 265), (104, 177), 32, (72, 102, 68)),
        ((261, 239), (336, 154), 23, (109, 120, 67)),
        ((258, 209), (180, 125), 26, (53, 89, 69)),
        ((273, 183), (289, 72), 21, (73, 106, 68)),
        ((194, 311), (146, 214), 21, (104, 118, 68)),
        ((192, 279), (115, 106), 19, (89, 107, 62)),
    ]:
        leaf_print(draw, start, end, width, color, vein)
    draw.line([(186, 374), (216, 323), (224, 272), (259, 222), (274, 178)],
              fill=(94, 76, 51), width=5, joint="curve")
    draw.line([(205, 348), (192, 294), (171, 241), (148, 177)],
              fill=(94, 76, 51), width=3, joint="curve")
    for x, y in [(266, 198), (255, 204), (245, 214)]:
        draw.ellipse((x - 6, y - 5, x + 6, y + 5), fill=(137, 71, 52))
    image.save(folder / "pressed-leaves.png")


def ridge_line(draw, seed, baseline, amplitude, tone):
    rng = Random(seed)
    ridge = [(x, round(baseline + amplitude * sin(x / 87 + seed)
                        + .34 * amplitude * cos(x / 29 - seed) + rng.randint(-4, 5)))
             for x in range(0, 568, 7)]
    draw.polygon([*ridge, (567, 378), (0, 378)], fill=tone)
    return ridge


def landscape(folder):
    image = Image.new("RGB", (560, 370))
    draw = ImageDraw.Draw(image)
    for y in range(370):
        t = min(y / 188, 1)
        draw.line((0, y, 560, y), fill=(round(100 + 113 * t), round(137 + 44 * t),
                                     round(159 - 28 * t)))
    draw.ellipse((320, 94, 356, 130), fill=(241, 193, 120))
    ridge_line(draw, 852, 153, 25, (109, 135, 130))
    ridge_line(draw, 421, 186, 30, (81, 116, 105))
    ridge = ridge_line(draw, 286, 231, 32, (64, 94, 75))
    rng = Random(845)
    for x, y in ridge[::2]:
        h = rng.randrange(7, 30)
        draw.polygon([(x - 6, y + 3), (x, y - h), (x + 7, y + 3)], fill=(56, 83, 69))
    draw.polygon([(0, 338), (113, 312), (181, 302), (245, 280), (299, 265),
                  (393, 253), (452, 240), (505, 243), (465, 251), (390, 278),
                  (322, 290), (252, 328), (177, 370), (0, 370)], fill=(121, 151, 139))
    for row in range(287, 370, 9):
        x = round(215 - (row - 290) * 1.75)
        draw.line((x, row, x + rng.randrange(26, 87), row), fill=(181, 169, 120), width=2)
    for x, y, h in [(10, 333, 97), (52, 317, 75), (95, 312, 57), (525, 310, 78),
                    (552, 320, 111)]:
        draw.line((x, y, x + 3, y - h), fill=(71, 63, 46), width=5)
        for i in range(5):
            crown_y = y - h + i * round(h * .15)
            half = 8 + i * 3
            draw.polygon([(x + 3, crown_y - 11), (x - half, crown_y + 13),
                          (x + half, crown_y + 11)], fill=(42 + i, 68 + i, 56 + i))
    grain = substrate(image.size, (128, 128, 128), 776, lambda x, y: 2 * cos((x + y) / 3))
    image.putdata([tuple(max(0, min(255, c + noise[0] - 128)) for c in color)
                   for color, noise in zip(image.getdata(), grain.getdata(), strict=True)])
    image.save(folder / "river-at-dusk.jpg", quality=94, subsampling=0)

    image = substrate((220, 285), (182, 162, 122), 685, lambda x, y: 2 * sin(x * .87))
    draw = ImageDraw.Draw(image)
    draw.ellipse((39, 34, 180, 200), fill=(141, 147, 113), outline=(102, 109, 82), width=2)
    draw.ellipse((105, 55, 142, 92), fill=(211, 185, 118))
    for x, y, h in [(92, 196, 114), (129, 196, 95), (69, 185, 49), (149, 190, 52)]:
        draw.line((x, y, x, y - h), fill=(50, 73, 61), width=3)
        for a in range(6):
            tip = y - h + a * round(h * .113)
            draw.polygon([(x, tip), (x - 4 - 3 * a, tip + 21),
                          (x + 4 + 3 * a, tip + 21)], fill=(61, 83, 66))
    for y in (217, 224, 232):
        draw.line((65, y, 156, y), fill=(111, 117, 89))
    image.save(folder / "ridge-study.png")


def finish_maps(folder):
    for name, tone, seed in [
        ("walnut", (112, 72, 49), 58),
        ("oak", (155, 113, 72), 251),
        ("linen", (153, 119, 86), 576),
        ("stoneware", (171, 101, 71), 40),
        ("celadon", (116, 149, 123), 782),
        ("ink-cloth", (72, 92, 77), 380),
    ]:
        def finish(x, y):
            if name in ("walnut", "oak"):
                return 7 * sin(y * .59 + .8 * sin(x / 30)) + 4 * sin(y / 12 + x / 50)
            if name in ("linen", "ink-cloth"):
                return 5 * sin(x * 2.73) + 4 * cos(y * 2.30)
            return 2 * sin(x / 10) + 2 * cos(y / 12)

        image = substrate((224, 112), tone, seed, finish)
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)
    botanical(folder)
    landscape(folder)


def textured(model, name, roughness, filename=None):
    return model.material(name, (1, 1, 1), roughness, base=filename or f"{name}.jpg")


def frame(model, wood, matte, art, x, y, width, height, mat_width):
    """Build the rabbet outward from the wall plane. The printed face remains recessed."""
    model.box(wood, (x, y, .013), (width, height, .026))
    model.box(matte, (x, y, .0285), (width - .040, height - .040, .005))
    inner_w, inner_h = width - 2 * mat_width, height - 2 * mat_width
    model.quad(art, [
        (x - inner_w / 2, y - inner_h / 2, .0325),
        (x + inner_w / 2, y - inner_h / 2, .0325),
        (x + inner_w / 2, y + inner_h / 2, .0325),
        (x - inner_w / 2, y + inner_h / 2, .0325),
    ])
    for side in (-1, 1):
        z = .034
        model.box(wood, (x + side * (width / 2 - .009), y, z), (.018, height, .018))
        model.box(wood, (x, y + side * (height / 2 - .009), z),
                  (width - .036, .018, .018))


def print_wall(folder, paired):
    name = "landscape" if paired else "botanical"
    model = Model(f"living128-wall-{name}", folder)
    wood = textured(model, "walnut" if paired else "oak", .51)
    mat = model.material("Cotton rag mount", (.87, .80, .64), .89)
    if paired:
        work = textured(model, "River at dusk", .87, "river-at-dusk.jpg")
        sketch = textured(model, "Ridge lithograph", .91, "ridge-study.png")
        frame(model, wood, mat, work, -.129, .032, .502, .427, .037)
        frame(model, wood, mat, sketch, .264, -.086, .231, .308, .028)
    else:
        work = textured(model, "Pressed-leaf study", .89, "pressed-leaves.png")
        frame(model, wood, mat, work, 0, 0, .580, .548, .041)
    return model


def relief(model, material, x, y, profiles):
    def ring(z, radius):
        return [(x + radius * cos(2 * pi * i / 36), y + radius * sin(2 * pi * i / 36), z)
                for i in range(36)]

    rings = [ring(z, radius) for z, radius in profiles]
    for first, second in pairwise(rings):
        for i in range(36):
            j = (i + 1) % 36
            model.quad(material, [first[i], first[j], second[j], second[i]])
    last = rings[-1]
    for i in range(0, 36, 2):
        model.quad(material, [(x, y, last[0][2]), last[i], last[i + 1], last[(i + 2) % 36]])


def book(model, cover, paper, x, y, z, width, height, depth, upright=False):
    model.box(paper, (x, y + height / 2, z), (width - .005, height - .005, depth - .005))
    model.box(cover, (x, y + height / 2, z + depth / 2 - .0025), (width, height, .005))
    if upright:
        for side in (-1, 1):
            model.box(cover, (x + side * (width / 2 - .002), y + height / 2, z),
                      (.004, height, depth))
    else:
        for face_y in (y + .002, y + height - .002):
            model.box(cover, (x, face_y, z), (width, .004, depth))


def display_ledge(folder):
    model = Model("living128-wall-ledge", folder)
    oak = textured(model, "oak", .53)
    clay = textured(model, "stoneware", .66)
    blue = textured(model, "celadon", .39)
    linen = textured(model, "ink-cloth", .80)
    paper = model.material("Ivory trimmed pages", (.74, .69, .49), .86)
    pale = model.material("White slip carving", (.74, .68, .43), .54)
    iron = model.material("Bronze ledge brackets", (.25, .17, .09), .57, .49)
    model.box(oak, (0, -.218, .072), (.724, .041, .144))
    model.box(oak, (0, -.155, .012), (.704, .150, .024))
    for x in (-.275, .275):
        model.box(iron, (x, -.263, .027), (.048, .072, .035))
        rod(model, iron, (x, -.283, .037), (x, -.230, .116), .014, .014, 10)
    relief(model, clay, -.108, .057, [(.009, .169), (.032, .178), (.045, .169)])
    relief(model, blue, -.108, .057, [(.043, .150), (.052, .147)])
    for start, end in pairwise([(-.168, -.047), (-.122, -.012), (-.098, .051),
                               (-.072, .093), (-.049, .145)]):
        rod(model, pale, (*start, .053), (*end, .053), .006, .005, 7)
    for cx, cy, dx, dy in [(-.122, -.013, -.064, .042), (-.106, .030, .061, .056),
                           (-.087, .068, -.064, .058), (-.062, .109, .040, .054)]:
        model.quad(pale, [(cx, cy, .055),
                          (cx + dx / 2 + dy * .22, cy + dy / 2 - dx * .22, .060),
                          (cx + dx, cy + dy, .055),
                          (cx + dx / 2 - dy * .22, cy + dy / 2 + dx * .22, .059)])
    for x, w, h, mat in [(.149, .041, .139, clay), (.200, .047, .177, linen),
                         (.246, .039, .151, oak)]:
        book(model, mat, paper, x, -.1975, .079, w, h, .103, upright=True)
        model.box(pale, (x, -.146, .131), (w * .68, .007, .004))
    return model


def bowl(model, exterior, lining, center, radius, height):
    # Both faces of the thrown rim remain visible from the usual high camera.
    # At the last inner ring the standard helper finishes the bottom of the bowl.
    circle_part(model, exterior, center, [
        (0, radius * .49, radius * .49), (height * .11, radius * .64, radius * .64),
        (height * .52, radius * .85, radius * .85), (height, radius, radius),
        (height, radius - .004, radius - .004),
        (height * .50, radius * .67, radius * .67),
    ], 24)
    circle_part(model, lining, (center[0], center[1] + height * .49, center[2]), [
        (0, radius * .66, radius * .66), (.001, radius * .65, radius * .65),
    ], 24)


def stoneware_top(folder):
    model = Model("living128-top-stoneware", folder)
    linen = textured(model, "linen", .85)
    clay = textured(model, "stoneware", .48)
    glaze = textured(model, "celadon", .39)
    gold = model.material("Pressure-turned edge", (.61, .38, .18), .48)
    slab(model, linen, .017, .236, .180, .014, .017)
    model.box(gold, (0, .018, .065), (.210, .003, .004))
    bowl(model, clay, glaze, (.020, .017, -.004), .072, .050)
    circle_part(model, glaze, (-.073, .017, .032), [
        (0, .024, .024), (.017, .028, .028), (.027, .023, .023),
    ], 18)
    return model


def reading_top(folder):
    model = Model("living128-top-reading", folder)
    linen = textured(model, "ink-cloth", .78)
    clay = textured(model, "stoneware", .53)
    paper = model.material("Deckled ivory pages", (.83, .73, .51), .88)
    gold = model.material("Foil-stamped linen binding", (.58, .38, .16), .49)
    book(model, linen, paper, -.036, 0, -.004, .168, .027, .162)
    book(model, clay, paper, -.048, .027, -.011, .138, .018, .133)
    model.box(gold, (-.049, .046, .036), (.077, .003, .012))
    circle_part(model, clay, (.080, 0, .042), [
        (0, .025, .025), (.020, .035, .035), (.050, .033, .033),
        (.067, .018, .018), (.083, .018, .018), (.083, .014, .014),
        (.056, .013, .013),
    ], 20)
    return model


def greenery_top(folder):
    model = Model("living128-top-greenery", folder)
    ceramic = textured(model, "celadon", .39)
    clay = textured(model, "stoneware", .64)
    stem = model.material("Russet bonsai branches", (.20, .11, .047), .87)
    grit = model.material("Dark potting grit", (.14, .087, .052), .94)
    blades = [
        model.material("Miniature jade leaf", (.21, .36, .13), .59),
        model.material("Lime new growth", (.32, .46, .17), .55),
    ]
    for blade in blades:
        model.materials[blade]["doubleSided"] = True
    slab(model, clay, .012, .197, .139, .047, .012)
    circle_part(model, ceramic, (0, .012, 0), [
        (0, .074, .052), (.028, .084, .061), (.043, .089, .065), (.049, .086, .064),
    ], 24)
    circle_part(model, grit, (0, .061, 0), [(0, .078, .056), (.004, .078, .056)], 24)
    joints = [(0, .064, 0), (-.018, .112, -.008), (.006, .159, .003), (.038, .195, -.008)]
    for radius, (start, end) in zip((.010, .008, .006), pairwise(joints), strict=True):
        rod(model, stem, start, end, radius, radius * .70, 10)
    rng = Random(1715)
    for i, (start, tip) in enumerate([
        (joints[1], (-.063, .137, .005)), (joints[2], (-.028, .174, -.030)),
        (joints[2], (.044, .172, .038)), (joints[3], (.051, .214, -.012)),
        (joints[3], (.018, .203, -.037)),
    ]):
        rod(model, stem, start, tip, .0045, .0025, 8)
        for k in range(5):
            angle = 2 * pi * k / 5 + rng.uniform(-.18, .18)
            leaf(model, blades[(k + i) % len(blades)], tip, angle,
                 .036 + rng.uniform(-.006, .006), .022, .007, .021)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="living-decor-maps-") as temp:
        folder = Path(temp)
        finish_maps(folder)
        for model in (print_wall(folder, False), print_wall(folder, True),
                      display_ledge(folder), stoneware_top(folder),
                      reading_top(folder), greenery_top(folder)):
            model.write(output)


if __name__ == "__main__":
    main()
