"""Build domestic wardrobe modules, with three finish scenes sharing live shelf sockets.

Cabinet fronts point along local -Z. Wall decor projects into the room along
local +Z. Shelf and tabletop heights are metres relative to their own mounts.
"""

from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_bank_fittings import veneers
from build_court_props import Model, ROOT
from build_domestic76_bedroom import cot
from build_domestic76_bedroom_textures import cloth_maps, woven
from build_focal_furniture import slab
from build_gallery_fittings import rod
from build_living128_decor import book, bowl, frame, leaf_print, substrate, textured
from build_parlor_seating import circle_part


DECKS = (.830, 1.345)
CROWN = 2.020


def cabinet_maps(folder):
    woods = [
        ("ash", (163, 132, 90), 144),
        ("oak", (145, 98, 60), 678),
        ("walnut", (92, 62, 44), 383),
    ]
    for name, tone, seed in woods:
        def grain(x, y):
            curl = sin(y * .027 + x * .012) + .57 * sin(y * .061 - x * .034)
            return 8 * sin(x * .48 + 2 * curl) + 4 * cos(x * 1.17 + 1.5 * curl)

        substrate((256, 320), tone, seed, grain).save(
            folder / f"{name}.jpg", quality=94, subsampling=0
        )
    rows = [
        ("blue-linen", (53, 74, 85), 379),
        ("green-linen", (48, 72, 66), 496),
        ("claret-linen", (67, 52, 58), 579),
        ("canvas", (174, 146, 106), 129),
        ("umber", (153, 91, 66), 223),
        ("celadon", (80, 129, 119), 525),
    ]
    for name, tone, seed in rows:
        texture = substrate((224, 128), tone, seed,
                            lambda x, y: 4 * sin(x * 2.17) + 4 * cos(y * 2.62))
        if name.endswith("-linen"):
            draw = ImageDraw.Draw(texture)
            textile = tuple(round(c * .82) for c in tone)
            for x in range(10, 224, 37):
                draw.line((x, 0, x, 128), fill=textile, width=1)
        texture.save(folder / f"{name}.jpg", quality=92, subsampling=0)


def botanical_map(folder):
    image = substrate((420, 335), (52, 81, 105), 139, lambda x, y: 2.3 * sin(y / 6))
    draw = ImageDraw.Draw(image)
    draw.rectangle((15, 15, 404, 319), outline=(98, 120, 133), width=2)
    pale = (192, 194, 163)
    faint = (135, 158, 150)
    stems = [
        ((196, 283), (163, 115)), ((201, 280), (274, 99)),
        ((216, 264), (326, 133)), ((189, 259), (100, 163)),
    ]
    for i, ((x, y), (a, b)) in enumerate(stems):
        draw.line([(x, y), ((x + a) // 2 + 8, (y + b) // 2), (a, b)],
                  fill=faint, width=3, joint="curve")
        for t, side in [(.24, -1), (.36, 1), (.49, -1), (.64, 1), (.77, -1)]:
            px, py = (x + (a - x) * t, y + (b - y) * t)
            leaf_print(draw, (px, py), (px + side * (35 + i * 2), py - 26),
                       9 - i, (131 + i * 8, 154 + i * 4, 145), pale)
        for dx, dy in [(-19, -9), (-10, -19), (0, -25), (10, -19), (19, -10)]:
            draw.line((a, b, a + dx, b + dy), fill=faint, width=2)
            for shift in (-4, 4):
                draw.ellipse((a + dx + shift - 4, b + dy - 4,
                              a + dx + shift + 4, b + dy + 3), fill=pale)
    image.save(folder / "yarrow-study.png", optimize=True)


def textile_map(folder):
    image = substrate((420, 290), (148, 117, 86), 285,
                      lambda x, y: 4 * sin(x * 2.71) + 4 * cos(y * 1.92))
    draw = ImageDraw.Draw(image)
    navy, brick, sand = (49, 66, 71), (151, 73, 63), (211, 182, 125)
    for x in (15, 401):
        draw.rectangle((x, 0, x + 6, 290), fill=navy)
    for y in (10, 269):
        draw.rectangle((10, y, 410, y + 10), fill=navy)
        draw.rectangle((27, y + 4, 395, y + 6), fill=sand)
    draw.rectangle((28, 33, 394, 254), fill=(103, 106, 89))
    for x in (105, 210, 315):
        for wide, high, tone in [(51, 98, navy), (44, 79, brick), (34, 63, sand),
                                  (25, 43, navy), (12, 21, (105, 138, 129))]:
            draw.polygon([(x, 144 - high), (x + wide, 144), (x, 144 + high),
                          (x - wide, 144)], fill=tone)
    for y in range(0, 290, 4):
        draw.line((3, y, 417, y), fill=(125, 110, 86))
    image.save(folder / "weaver-study.png", optimize=True)


def box(model, m, left, right, lower, upper, front, rear):
    model.box(m, ((left + right) / 2, (lower + upper) / 2, (front + rear) / 2),
              (right - left, upper - lower, rear - front))


def pull(model, m, x, y, z, length):
    for side in (-1, 1):
        dx = x + side * length * .43
        rod(model, m, (dx, y, z + .011), (dx, y, z), .008, .008, 8)
    rod(model, m, (x - length / 2, y, z), (x + length / 2, y, z), .009, .009, 10)


def wardrobe(model, tier, hanging):
    names = ["ash", "oak", "walnut"]
    backs = ["blue-linen", "green-linen", "claret-linen"]
    timber = textured(model, names[tier], [.64, .56, .43][tier])
    recess = textured(model, backs[tier], .86)
    paint = model.material("Painted cabinet fronts",
                           [(.44, .48, .45), (.21, .32, .30), (.23, .15, .12)][tier], .57)
    hardware = model.material("Satin stamped hardware",
                              [(.47, .51, .48), (.50, .36, .18), (.62, .45, .21)][tier],
                              .42, .52)
    dark = model.material("Inner case and drawer reveals", (.075, .068, .055), .8)
    wick = textured(model, "canvas", .87) if tier == 1 else timber

    for x in (-.395, .395):
        for z in (-.216, .223):
            model.box(dark, (x, .021, z), (.091, .042, .110))
    box(model, timber, -.459, .459, .039, .132, -.294, .286)
    for left, right in [(-.457, -.405), (.405, .457)]:
        box(model, timber, left, right, .112, 1.984, -.289, .302)
    box(model, timber, -.457, .457, .122, .157, -.290, .304)
    box(model, recess, -.405, .405, .157, 1.974, .240, .306)
    box(model, timber, -.469, .469, 1.946, 1.987, -.294, .310)
    box(model, timber, -.485, .485, 1.987, CROWN, -.317, .326)

    open_right = -.024 if hanging else .405
    open_center = (-.405 + open_right) * .5
    open_width = open_right + .405
    if hanging:
        box(model, timber, -.024, .025, .155, 1.974, -.271, .244)
    for level in DECKS:
        box(model, timber, -.405, open_right, level - .037, level, -.270, .239)
        box(model, paint, -.404, open_right - .001, level - .034, level - .005, -.289, -.267)

    # Lower drawer treatments leave the two main display shelves untouched.
    y, h = .380, .384
    model.box(dark, (open_center, y, -.255), (open_width - .011, h + .033, .075))
    if tier == 0:
        for dy in (-.101, .102):
            model.box(paint, (open_center, y + dy, -.296), (open_width - .023, .175, .026))
            pull(model, hardware, open_center, y + dy + .012, -.322, .100)
    elif tier == 1:
        model.box(timber, (open_center, y, -.294), (open_width - .021, h, .032))
        model.box(wick, (open_center, y - .011, -.314), (open_width - .099, .275, .010))
        pull(model, hardware, open_center, .505, -.323, .123)
        for x in (-.390, open_right - .016):
            model.box(paint, (x, 1.767, -.290), (.019, .275, .039))
    else:
        model.box(timber, (open_center, y, -.294), (open_width - .021, h, .033))
        for cy in (.242, .518):
            model.box(hardware, (open_center, cy, -.312), (open_width - .063, .006, .007))
        for i in range(8 if hanging else 16):
            x = -.365 + i * .043
            model.box(paint, (x, y - .019, -.308), (.019, .224, .013))
        pull(model, hardware, open_center, .465, -.323, .138)
        model.box(hardware, (0, 1.974, -.301), (.896, .010, .010))

    if hanging:
        # The door closes the independent hanging half. The other face stays open.
        box(model, timber, .038, .400, .163, 1.938, -.288, -.245)
        box(model, paint, .074, .364, .225, 1.866, -.303, -.284)
        for i in range(15):
            cy = .334 + .084 * i
            model.box(dark, (.219, cy, -.307), (.267, .014, .010))
            model.box(timber, (.219, cy + .024, -.313), (.272, .031, .019))
        pull(model, hardware, .076, .985, -.325, .063)
        for cy in (.329, 1.750):
            model.box(hardware, (.388, cy, -.300), (.016, .054, .017))


def wardrobe_scenes(folder, output, hanging):
    name = "hanging-bay" if hanging else "wardrobe"
    model = Model(f"bedroom132-{name}", folder)
    groups = []
    for tier in range(3):
        start = len(model.materials)
        wardrobe(model, tier, hanging)
        groups.append(range(start, len(model.materials)))

    def split(doc):
        source = doc["meshes"][0]["primitives"]
        doc["meshes"], doc["nodes"], doc["scenes"] = [], [], []
        for i, (tier, materials) in enumerate(zip(("serviceable", "refined", "premium"), groups)):
            doc["meshes"].append({"name": tier,
                                  "primitives": [p for p in source if p["material"] in materials]})
            doc["nodes"].append({"name": tier, "mesh": i})
            doc["scenes"].append({"name": tier, "nodes": [i]})

    model.write(output, configure_scene=split)


def wall_art(folder, textile):
    name = "textile" if textile else "botanical"
    model = Model(f"bedroom132-wall-{name}", folder)
    wood = textured(model, "walnut" if textile else "oak", .52)
    matte = model.material("Handmade rag mount", (.78, .73, .59), .91)
    art = textured(model, "Woven field" if textile else "Yarrow cyanotype", .83,
                   "weaver-study.png" if textile else "yarrow-study.png")
    width, height, mat_width = (.642, .480, .031) if textile else (.564, .464, .045)
    frame(model, wood, matte, art, 0, 0, width, height, mat_width)
    if textile:
        brass = model.material("Small round-headed textile buttons", (.52, .39, .22), .44, .43)
        for x in (-.291, .291):
            rod(model, brass, (x, .209, .040), (x, .209, .048), .009, .009, 10)
    return model


def reading(folder):
    model = Model("bedroom132-top-reading", folder)
    green = textured(model, "green-linen", .84)
    warm = textured(model, "umber", .72)
    paper = model.material("Edges of planed paper", (.77, .69, .49), .91)
    metal = model.material("Rounded spectacle rims", (.36, .27, .15), .47, .43)
    detail = model.material("Muted gold case stamping", (.74, .54, .27), .52)
    book(model, green, paper, -.012, 0, -.004, .236, .032, .163)
    book(model, warm, paper, -.042, .032, -.008, .157, .024, .117)
    model.box(detail, (-.050, .057, -.038), (.076, .002, .013))
    # Open spectacle rims preserve the silhouette even when the reading set is near an edge.
    for cx in (-.034, .036):
        radius = .026
        for i in range(10):
            a, b = 2 * pi * i / 10, 2 * pi * (i + 1) / 10
            p = (cx + radius * cos(a), .061, .004 + radius * .77 * sin(a))
            q = (cx + radius * cos(b), .061, .004 + radius * .77 * sin(b))
            rod(model, metal, p, q, .0026, .0026, 6)
    rod(model, metal, (-.008, .062, .004), (.010, .062, .004), .0028, .0028, 8)
    for x, end in [(-.058, -.073), (.060, .075)]:
        rod(model, metal, (x, .061, .001), (end, .063, .049), .003, .003, 8)
    return model


def ceramic(folder):
    model = Model("bedroom132-top-ceramic", folder)
    canvas = textured(model, "canvas", .88)
    glaze = textured(model, "celadon", .36)
    clay = textured(model, "umber", .58)
    slip = model.material("Warm porcelain slip", (.77, .74, .57), .43)
    slab(model, canvas, .014, .248, .174, .016, .014)
    bowl(model, glaze, slip, (-.053, .014, -.008), .061, .039)
    circle_part(model, clay, (.063, .014, -.006), [
        (0, .037, .034), (.021, .045, .041), (.069, .043, .039),
        (.089, .035, .034),
    ], 20)
    circle_part(model, glaze, (.063, .097, -.006), [
        (0, .035, .035), (.010, .036, .036), (.016, .027, .027),
        (.023, .010, .010), (.032, .010, .010),
    ], 20)
    return model


def cot_scenes(folder, output):
    # All three covers use the original mattress and its draped cloth mesh.
    veneers(folder)
    cloth_maps(folder)
    model = cot(folder)
    model.name = "bedroom132-cot"
    originals = {material["name"]: index for index, material in enumerate(model.materials)}
    old_quilt = originals["Blue-grey woven quilt and rust band"]
    old_binding = originals["Dark petrol saddle stitch binding"]
    styles = [
        ("serviceable", (97, 126, 144), (153, 177, 182), (52, 76, 92)),
        ("refined", (113, 145, 115), (207, 196, 146), (61, 94, 69)),
        ("premium", (139, 88, 102), (207, 155, 109), (89, 44, 58)),
    ]
    choices = []
    for index, (name, background, light, border) in enumerate(styles):
        image = Image.new("RGB", (320, 320), background)
        draw = ImageDraw.Draw(image)
        if index == 0:
            for x in range(24, 320, 39):
                draw.line((x, 0, x, 320), width=3, fill=light)
                draw.line((x + 5, 0, x + 5, 320), width=2, fill=border)
        elif index == 1:
            for y in range(16, 320, 45):
                for x in range(18, 320, 34):
                    offset = 17 * ((y // 45) % 2)
                    draw.line((x - 5 + offset, y, x + 5 + offset, y), width=3, fill=light)
        else:
            for y in range(22, 320, 60):
                for x in range(20, 320, 44):
                    offset = 22 * ((y // 60) % 2)
                    x += offset
                    draw.line([(x - 13, y), (x, y - 8), (x + 13, y),
                               (x, y + 8), (x - 13, y)], fill=light, width=3)
        draw.rectangle((0, 288, 319, 319), fill=border)
        for y in (295, 307):
            draw.line((0, y, 320, y), width=3, fill=light)
        woven(image, 13200 + index)
        name_map = f"{name}-cot-quilt.jpg"
        image.save(folder / name_map, quality=94, subsampling=0)
        quilt = model.material(f"{name} woven quilt", (1., 1., 1.), .90, base=name_map)
        binding = model.material(f"{name} stitched binding", tuple(c / 255 for c in border), .87)
        choices.append((name, {old_quilt: quilt, old_binding: binding}))

    def split(doc):
        source = doc["meshes"][0]["primitives"]
        doc["meshes"], doc["nodes"], doc["scenes"] = [], [], []
        for index, (name, materials) in enumerate(choices):
            primitives = [dict(p, material=materials.get(p["material"], p["material"]))
                          for p in source]
            doc["meshes"].append({"name": name, "primitives": primitives})
            doc["nodes"].append({"name": name, "mesh": index})
            doc["scenes"].append({"name": name, "nodes": [index]})

    model.write(output, configure_scene=split)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="bedroom132-maps-") as temp:
        folder = Path(temp)
        cabinet_maps(folder)
        botanical_map(folder)
        textile_map(folder)
        for hanging in (False, True):
            wardrobe_scenes(folder, output, hanging)
        for model in (wall_art(folder, False), wall_art(folder, True),
                      reading(folder), ceramic(folder)):
            model.write(output)
        cot_scenes(folder, output)


if __name__ == "__main__":
    main()
