"""Build original bath fittings on a dry rim or a signed finished wall face.

The rim uses local y=0 as its support. Wall objects mount at y=0, z=0 and
project along local -Z, toward the usable side.
"""

from argparse import ArgumentParser
from math import cos, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_parlor_seating import circle_part


def make_texture(folder, name, tone, seed, linen=False):
    rng = Random(seed)
    image = Image.new("RGB", (224, 280))
    for y in range(image.height):
        for x in range(image.width):
            grain = rng.randrange(-3, 4) + 2 * sin(x / 13 + cos(y / 28))
            if linen:
                weave = 3 * sin(tau * x / 4.3) * cos(tau * y / 4.8)
                bordered = (23 <= y <= 40 or 238 <= y <= 254)
                if bordered:
                    grain -= 21 if y % 4 in (0, 1, 2) else 7
                grain += weave
            else:
                grain += 3 * sin(y / 10 + cos(x / 22))
                if rng.randrange(270) == 0:
                    grain -= 10
            image.putpixel((x, y), tuple(round(c + grain) for c in tone))
    image.save(folder / name, quality=94, subsampling=0)


def glaze(model, name, filename):
    return model.material(name, (1, 1, 1), .37, .04, base=filename)


def brass(model):
    return model.material("Detailed washed brass", (.52, .40, .25), .37, .53)


def small_plate(model, mat, x, y, z, half_w, half_d):
    circle_part(model, mat, (x, y, z), [
        (0, half_w * .82, half_d * .83),
        (.004, half_w, half_d),
        (.011, half_w, half_d),
        (.015, half_w * .94, half_d * .91),
        (.011, half_w * .84, half_d * .81),
    ], 24)


def soap_bar(model, mat, x, y, z, half_w, half_d):
    circle_part(model, mat, (x, y, z), [
        (0, half_w * .91, half_d * .92),
        (.005, half_w, half_d),
        (.018, half_w * .96, half_d * .97),
        (.022, half_w * .77, half_d * .80),
    ], 20)


def soap_rim(folder):
    model = Model("bath124-soap-rim", folder)
    ceramic = glaze(model, "Ivory ceramic with speckled glaze", "chalk.jpg")
    soap = model.material("Honey soap bar", (.69, .36, .126), .62)
    small_plate(model, ceramic, 0, 0, 0, .0288, .053)
    soap_bar(model, soap, -.001, .011, -.002, .020, .035)
    return model


def screw(model, material, x, y, z):
    rod(model, material, (x, y, z), (x, y, z - .004), .007, .007, 10)
    model.box(material, (x, y, z - .006), (.009, .003, .003))


def soap_wall(folder):
    model = Model("bath124-soap-wall", folder)
    ceramic = glaze(model, "Warm celadon on pressed soap cup", "celadon.jpg")
    metal = brass(model)
    soap = glaze(model, "Chalk oat soap puck", "chalk.jpg")
    model.box(ceramic, (0, -.018, -.006), (.164, .076, .012))
    for x in (-.056, .056):
        screw(model, metal, x, -.022, -.014)
        rod(model, metal, (x, -.041, -.013), (x, -.011, -.082), .008, .010, 12)
    small_plate(model, ceramic, 0, -.009, -.068, .093, .049)
    soap_bar(model, soap, -.009, .002, -.070, .032, .023)
    return model


def drape(model, mat, x, width, length, z, top):
    cols, rows = 12, 9

    def point(i, j):
        u, v = i / cols, j / rows
        hang = sin(tau * u) * v * .010
        pleat = cos(5 * tau * u) * (.004 + .009 * v)
        return (x + (u - .5) * width + .007 * sin(v * 1.8) * cos(tau * u),
                top - v * length + hang, z + pleat - .008 * sin(v * 2.3))

    for row in range(rows):
        for col in range(cols):
            model.quad(
                mat, [point(col + 1, row + 1), point(col, row + 1),
                      point(col, row), point(col + 1, row)],
                (col / cols, row / rows, (col + 1) / cols, (row + 1) / rows),
            )
    return [point(col, 0) for col in range(cols + 1)]


def towel_rack(folder):
    model = Model("bath124-towel-rack", folder)
    metal = brass(model)
    matte = model.material("Darkened mount inset", (.19, .20, .18), .64, .28)
    ivory = model.material("Terry cotton and olive dobby hem", (1, 1, 1), .94,
                           base="ivory-linen.jpg")
    seafoam = model.material("Seafoam woven face towel", (1, 1, 1), .94,
                             base="sage-linen.jpg")
    model.materials[ivory]["doubleSided"] = True
    model.materials[seafoam]["doubleSided"] = True
    for x in (-.217, .217):
        model.box(matte, (x, 0, -.005), (.053, .062, .010))
        model.box(metal, (x, 0, -.013), (.048, .051, .013))
        screw(model, matte, x, -.016, -.022)
        rod(model, metal, (x, 0, -.018), (x, .005, -.073), .014, .010, 14)
    rod(model, metal, (-.223, .005, -.072), (.223, .005, -.072), .011, .011, 16)
    # The rear hem stops higher than the front so both folds remain legible.
    for mat, x, width, length in (
        (ivory, -.088, .192, .301),
        (seafoam, .103, .142, .233),
    ):
        rear = drape(model, mat, x, width, length * .77, -.066, .018)
        front = drape(model, mat, x, width, length, -.082, .019)
        for i in range(len(rear) - 1):
            model.quad(mat, [front[i], front[i + 1], rear[i + 1], rear[i]])
    return model


def pump(model, jar, metal, x, z):
    circle_part(model, jar, (x, 0, z), [
        (0, .027, .027), (.007, .034, .034), (.116, .034, .034),
        (.132, .026, .026), (.137, .016, .016),
    ], 24)
    circle_part(model, metal, (x, .135, z), [
        (0, .014, .014), (.021, .015, .015), (.030, .008, .008),
    ], 16)
    model.box(metal, (x, .169, z - .010), (.026, .011, .036))
    model.box(metal, (x, .161, z - .029), (.020, .015, .012))


def toiletry_ledge(folder):
    model = Model("bath124-toiletry-ledge", folder)
    slab = glaze(model, "Fine mineral terrazzo ledge", "chalk.jpg")
    cup = glaze(model, "Hazy turquoise stoneware", "celadon.jpg")
    jar = glaze(model, "Pale sandstone dispenser", "stoneware.jpg")
    metal = brass(model)
    linen = model.material("Rolled flax washcloth", (1, 1, 1), .95, base="ivory-linen.jpg")

    # The wall ledge itself provides all the pictured objects' support.
    model.box(slab, (0, -.015, -.063), (.542, .030, .116))
    model.box(slab, (0, -.007, -.120), (.536, .011, .007))
    for x in (-.205, .205):
        model.box(metal, (x, -.043, -.006), (.057, .081, .012))
        screw(model, metal, x, -.060, -.014)
        rod(model, metal, (x, -.061, -.012), (x, -.023, -.091), .009, .009, 12)
    pump(model, jar, metal, -.164, -.066)
    circle_part(model, cup, (.158, 0, -.067), [
        (0, .028, .028), (.007, .034, .034), (.079, .037, .037),
        (.087, .035, .035), (.086, .029, .029),
        (.019, .026, .026), (.015, .018, .018),
    ], 24)
    roll_center = (.026, -.073)
    roll_ends = (-.053, .076)
    radius, facets = .026, 20
    rod(model, linen, (roll_ends[0], *roll_center), (roll_ends[1], *roll_center),
        radius, radius, facets)
    for x in roll_ends:
        rim = [
            (x, roll_center[0] + radius * cos(i * tau / facets),
             roll_center[1] + radius * sin(i * tau / facets))
            for i in range(facets)
        ]
        for i in range(0, facets, 2):
            edge = [rim[(i + j) % facets] for j in range(3)]
            if x == roll_ends[0]:
                edge.reverse()
            model.quad(linen, [(x, *roll_center), *edge])
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    target = parser.parse_args().output
    target.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="bath-fittings-art-") as folder:
        path = Path(folder)
        make_texture(path, "chalk.jpg", (214, 207, 184), 12471)
        make_texture(path, "celadon.jpg", (102, 153, 144), 12472)
        make_texture(path, "stoneware.jpg", (191, 147, 106), 12473)
        make_texture(path, "ivory-linen.jpg", (223, 215, 188), 12474, linen=True)
        make_texture(path, "sage-linen.jpg", (137, 170, 157), 12475, linen=True)
        for build in (soap_rim, soap_wall, towel_rack, toiletry_ledge):
            build(path).write(target)


if __name__ == "__main__":
    main()