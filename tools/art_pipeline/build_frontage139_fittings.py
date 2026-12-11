"""Build two original frontage yard fixtures for a shared live-stock deck.

The floor is Y=0 and local -Z faces the working side. The usable top is Y=.800,
covering X [-.310,.310] and Z [-.280,.040] with no decorative or fixed objects.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_kitchen_wall_run import slab
from build_living128_decor import substrate
from build_parlor_seating import circle_part


TOP = .800


def textures(folder):
    timber = lambda x, y: (
        5.8 * sin(y * .32 + 1.12 * sin(x / 65 + y / 29))
        + 3.7 * cos(y * 1.14 + sin(x / 57))
        + 1.6 * sin(y * 2.66 + x / 39)
    )
    metals = lambda x, y: 7 * sin(y * 1.72 + cos(x / 88)) + 3 * sin(x / 47 + y / 19)
    duck = lambda x, y: 3.8 * sin(x * 2.21) + 4.7 * cos(y * 2.38)
    for name, base, noise, seed in (
        ("limed-ash", (182, 153, 117), timber, 139310),
        ("oiled-larch", (172, 116, 69), timber, 139311),
        ("galvanised-steel", (170, 184, 186), metals, 139312),
        ("cotton-duck", (218, 202, 161), duck, 139313),
    ):
        substrate((288, 160), base, seed, noise).save(
            folder / f"{name}.jpg", quality=94, subsampling=0
        )
    label = substrate((256, 112), (192, 150, 56), 139505, lambda x, y: sin(y * .92))
    face = ImageDraw.Draw(label)
    face.rectangle((4, 5, 251, 106), outline=(82, 66, 39), width=2)
    for x in (-6, 10, 227, 243):
        face.polygon([(x, 8), (x+6, 8), (x-1, 101), (x-7, 101)], fill=(82, 66, 39))
    face.text((128, 46), "YARD", fill=(52, 49, 38), anchor="mm")
    face.text((128, 63), "WORK STATION", fill=(52, 49, 38), anchor="mm")
    label.save(folder / "yard-plate.png", optimize=True)


def finished(model, title, image, roughness, metallic=0.):
    return model.material(title, (1, 1, 1), roughness, metallic, base=image)


def hex_bolt(model, metal, x, z, y):
    circle_part(model, metal, (x, y, z), [(0, .010, .010), (.006, .009, .009)], 6)


def yard_bench(folder):
    model = Model("frontage139-workbench", folder)
    ash = finished(model, "Limed ash pressure-sealed deck", "limed-ash.jpg", .63)
    zinc = finished(model, "Galvanised gussets", "galvanised-steel.jpg", .47, .47)
    frame = model.material("Powder coated tube", (.095, .154, .171), .53, .22)
    shadows = model.material("Rubber and plate shadows", (.052, .070, .071), .76)
    high_vis = finished(model, "Lettered yard plate", "yard-plate.png", .62)
    for x in (-.380, .380):
        for z in (-.261, .260):
            model.box(shadows, (x, .009, z), (.121, .018, .118))
            model.box(zinc, (x, .022, z), (.116, .010, .113))
            model.box(frame, (x, .387, z), (.057, .729, .056))
            for off in (-.042, .042):
                hex_bolt(model, zinc, x + off, z, .027)
        model.box(frame, (x, .179, 0), (.061, .043, .570))
        model.box(frame, (x, .721, 0), (.067, .064, .583))
        rod(model, zinc, (x, .197, .251), (x, .665, -.252), .012, .012, 8)
    for z in (-.261, .260):
        model.box(frame, (0, .187, z), (.781, .053, .054))
        model.box(frame, (0, .724, z), (.827, .064, .059))
    # Two open cubbies are volumes between actual rails and boards.
    model.box(ash, (0, .230, 0), (.798, .048, .562))
    model.box(frame, (0, .341, .030), (.032, .182, .450))
    for z in (-.247, .249):
        model.box(zinc, (0, .239, z), (.798, .034, .03))
    model.box(zinc, (0, .663, .279), (.809, .028, .03))

    slab(model, ash, -.463, .463, -.354, .354, .750, TOP)
    model.box(zinc, (0, .765, -.350), (.930, .027, .013))
    model.box(frame, (0, .817, .307), (.865, .036, .034))
    model.box(zinc, (0, .911, .299), (.898, .020, .066))
    for i in range(11):
        # Perforated slotted rail reads through gaps between the folded ribs.
        x = -.391 + .0782*i
        model.box(zinc, (x, .868, .286), (.042, .085, .019))
    for x in (-.424, .424):
        model.box(zinc, (x, .817, .269), (.053, .054, .080))
    model.box(shadows, (-.269, .724, -.298), (.194, .072, .025))
    model.box(high_vis, (-.269, .724, -.312), (.179, .059, .007))
    return model


def apron(model, linen, welt, green):
    # Clamped fabric fascia below the available goods. Its seam follows the folds.
    xs = [-.377, -.275, -.169, -.056, .055, .167, .272, .377]
    fold = [-.352, -.373, -.356, -.375, -.356, -.373, -.354, -.365]
    for i, (x0, x1) in enumerate(pairwise(xs)):
        z0, z1 = fold[i:i+2]
        u0, u1 = i / (len(xs)-1), (i+1) / (len(xs)-1)
        model.quad(linen, [(x1,.607,z1), (x0,.607,z0), (x0,.742,-.353), (x1,.742,-.353)],
                   (u0, 0, u1, 1))
        def seam(x, y, bottom):
            return x, y, bottom + (-.353 - bottom) * (y - .607) / (.742 - .607) - .001

        model.quad(green, [seam(x1,.623,z1), seam(x0,.623,z0),
                          seam(x0,.637,z0), seam(x1,.637,z1)])
        rod(model, welt, (x0,.607,z0), (x1,.607,z1), .0051, .0051, 8)
    for x in (-.377, .377):
        rod(model, welt, (x,.742,-.352), (x,.608,fold[0 if x < 0 else -1]), .004, .004, 8)


def public_counter(folder):
    model = Model("frontage139-counter", folder)
    timber = finished(model, "Oiled outdoor larch", "oiled-larch.jpg", .53)
    ash = finished(model, "Warm sealed display deck", "limed-ash.jpg", .56)
    canvas = finished(model, "Natural woven canvas", "cotton-duck.jpg", .87)
    model.materials[canvas]["doubleSided"] = True
    trim = model.material("Moss enamel trim", (.121, .251, .202), .54, .12)
    contrast = model.material("Dark woven piping", (.18, .25, .20), .86)
    reveal = model.material("Shadows between timber boards", (.142, .098, .056), .71)
    silver = model.material("Brass-plated cap screws", (.592, .420, .209), .51, .44)

    for x in (-.385, .385):
        for z in (-.253, .248):
            model.box(contrast, (x, .014, z), (.099, .028, .101))
            model.box(timber, (x, .385, z), (.076, .724, .071))
            model.box(trim, (x, .103, z), (.086, .041, .080))
        for y in (.144, .696):
            model.box(trim, (x, y, 0), (.065, .056, .580))
        for z in (-.152, -.050, .052, .154):
            model.box(timber, (x, .431, z), (.049, .481, .081))
        for z in (-.254, .247):
            hex_bolt(model, silver, x, z, .723)
    model.box(timber, (0, .168, -.008), (.824, .039, .543))
    model.box(reveal, (0, .424, .271), (.798, .517, .035))
    for i in range(8):
        x = -.349 + i * .100
        model.box(timber, (x, .427, .284), (.089, .490, .043))
    model.box(trim, (0, .693, .270), (.851, .059, .052))
    model.box(reveal, (0, .725, -.322), (.821, .049, .059))
    apron(model, canvas, contrast, trim)

    slab(model, timber, -.454, .454, -.354, .361, .742, .769)
    slab(model, ash, -.462, .462, -.361, .369, .769, TOP)
    model.box(trim, (0, .764, -.360), (.920, .020, .016))
    # Low outer edge rails keep the table open to the camera and the public.
    model.box(trim, (0, .814, .338), (.873, .028, .042))
    for x in (-.424, .424):
        model.box(timber, (x, .809, .219), (.056, .018, .205))
        for z in (.139, .296):
            hex_bolt(model, silver, x, z, .818)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="frontage139-textures-") as directory:
        folder = Path(directory)
        textures(folder)
        for model in (yard_bench(folder), public_counter(folder)):
            model.write(output)


if __name__ == "__main__":
    main()
