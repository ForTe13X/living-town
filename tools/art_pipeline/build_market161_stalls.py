"""Build three original market counters sharing the same finite-stock deck.

The floor is Y=0. The customer faces the counter from local -Z. The signed
load plane at Y=.85 spans X [-.35, .35] and Z [-.295, .035].
"""

from argparse import ArgumentParser
from math import cos, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_retail154_sales import front_card
from build_workshop157_bench import finish, mapped


def timber(x, y):
    wave = y + 3.8 * sin(.028 * x) + 1.8 * sin(.070 * x + .042 * y)
    growth = .41 * sin(wave * .42) + .21 * sin(wave * 1.35)
    pores = .18 * cos(.09 * x + 1.8 * y) * sin(.07 * x - .91 * y)
    return growth + pores


def painted_timber(x, y):
    worn_patch = (sin(.037 * x + .19 * y) * cos(.071 * y - .037 * x)) ** 4
    return .30 * timber(x, y) + .43 * worn_patch + .17 * sin(.08 * x + .034 * y)


def canvas(x, y):
    weave = .32 * sin(1.57 * x) * sin(1.57 * y)
    herringbone = .30 * cos((x + abs((y % 24) - 12)) * .60)
    return weave + herringbone + .22 * sin(.08 * x + .052 * y)


def bake(folder):
    finish(folder, "pine", (176, 132, 83), timber, .31, 153, 0, 16101)
    finish(folder, "ash", (191, 157, 108), timber, .25, 165, 0, 16102)
    finish(folder, "green", (72, 120, 93), painted_timber, .24, 173, 0, 16103)
    finish(folder, "ivory", (193, 170, 128), painted_timber, .27, 179, 0, 16104)
    finish(folder, "oxblood", (118, 68, 55), painted_timber, .22, 163, 0, 16105)
    finish(folder, "indigo", (63, 91, 114), painted_timber, .23, 161, 0, 16106)
    finish(folder, "twill", (53, 79, 104), canvas, .34, 206, 0, 16107)


def plate(model, folder, word, field, ink):
    size = (256, 64)
    image = Image.new("RGB", size, field)
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((6, 6, 249, 57), radius=10, outline=ink, width=2)
    for x in (15, 240):
        draw.ellipse((x - 2, 30, x + 2, 34), fill=ink)
    draw.text((128, 32), word, anchor="mm", font=ImageFont.load_default(size=34), fill=ink)
    filename = f"{word.lower()}-plate.png"
    image.save(folder / filename)
    return model.material(f"{word.title()} enamel sign", (1., 1., 1.), .68, base=filename)


def worktop(model, timber_material):
    # Rounded-over edge is below the stock plane. The flat top clears the load area.
    def perimeter(y, half_width, front, rear):
        return [(-half_width, y, rear), (half_width, y, rear),
                (half_width, y, front), (-half_width, y, front)]

    model.box(timber_material, (0., .815, -.025), (.930, .052, .745))
    lower = perimeter(.841, .465, -.3975, .3475)
    upper = perimeter(.850, .456, -.3885, .3385)
    model.quad(timber_material, upper)
    for index in range(4):
        following = (index + 1) % 4
        model.quad(timber_material, [lower[index], lower[following],
                                    upper[following], upper[index]])


def floor_frame(model, painted, shoe, shelf, *, leg, shelf_z, shelf_depth):
    for x in (-.378, .378):
        for z in (-.292, .276):
            model.box(shoe, (x, .011, z), (leg + .016, .022, leg + .016))
            model.box(painted, (x, .405, z), (leg, .766, leg))
        for y in (.251, .739):
            model.box(painted, (x, y, -.008), (leg, .061, .575))
    for z in (-.294, .274):
        model.box(painted, (0., .737, z), (.775, .081, .044))
    model.box(shelf, (0., .264, shelf_z), (.739, .034, shelf_depth))


def bolt(model, hardware, x, y, z):
    model.box(hardware, (x, y, z), (.016, .016, .013))


def produce(folder):
    model = Model("market161-produce", folder)
    pine = mapped(model, "Oiled orchard pine", "pine", metallic=0.)
    green = mapped(model, "Wear through orchard-green paint", "green", metallic=0.)
    dark = model.material("Dark footing and brackets", (.10, .15, .116), .80, .22)
    zinc = model.material("Galvanized fasteners", (.57, .59, .54), .49, .59)
    sign = plate(model, folder, "ORCHARD", (42, 79, 58), (237, 224, 174))

    floor_frame(model, green, dark, pine, leg=.067, shelf_z=.009, shelf_depth=.504)
    worktop(model, pine)
    # Air passes through the orchard counter's crate-shelf facing.
    for n in range(-4, 5):
        x = n * .079
        model.box(green if n % 2 else pine, (x, .491, -.302), (.067, .405, .025),
                  (.09 * (n + 4), 0., .09 * (n + 4) + .23, 1.))
    for y in (.290, .686):
        model.box(green, (0., y, -.328), (.778, .047, .037))
        for x in (-.365, .365):
            bolt(model, zinc, x, y, -.349)
    model.box(pine, (0., .631, -.345), (.426, .111, .032))
    front_card(model, sign, 0., .632, -.362, .394, .094)
    # A raised rear ledge is for the vendor. The public load area stays level.
    for x in (-.379, .379):
        model.box(green, (x, .920, .269), (.055, .146, .055))
        model.box(zinc, (x, .857, .269), (.081, .014, .074))
    model.box(pine, (0., .989, .258), (.825, .037, .152))
    model.box(green, (0., 1.020, .322), (.829, .035, .026))
    return model


def pantry(folder):
    model = Model("market161-pantry", folder)
    pine = mapped(model, "Oiled pantry pine", "pine", metallic=0.)
    ivory = mapped(model, "Scrubbed cream beadboard", "ivory", metallic=0.)
    red = mapped(model, "Oxblood kicker and moulding", "oxblood", metallic=0.)
    dark = model.material("Inset cabinet seams", (.16, .089, .067), .85)
    brass = model.material("Recessed aged brass pulls", (.48, .28, .11), .58, .63)
    sign = plate(model, folder, "PANTRY", (124, 64, 47), (241, 219, 172))

    floor_frame(model, red, dark, pine, leg=.071, shelf_z=.014, shelf_depth=.509)
    worktop(model, pine)
    model.box(red, (0., .109, -.236), (.848, .121, .111))
    model.box(dark, (0., .459, -.294), (.790, .600, .036))
    for n in range(-6, 7):
        x = n * .059
        model.box(ivory, (x, .455, -.323), (.056, .562, .027),
                  (.06 * (n + 6), 0., .06 * (n + 6) + .20, 1.))
    for x in (-.394, .394):
        model.box(red, (x, .466, -.342), (.055, .582, .049))
        model.box(ivory, (x, .448, .001), (.037, .516, .575))
    for y in (.179, .719):
        model.box(red, (0., y, -.344), (.838, .044, .048))
    model.box(ivory, (0., .596, -.350), (.391, .125, .041))
    front_card(model, sign, 0., .598, -.372, .362, .092)
    for x in (-.201, .201):
        model.box(red, (x, .408, .266), (.376, .459, .026))
        model.box(ivory, (x, .408, .281), (.317, .395, .016))
        pull_x = x * .30
        model.box(brass, (pull_x, .446, .298), (.027, .052, .014))
        model.box(dark, (pull_x, .444, .306), (.017, .017, .008))
    model.box(red, (0., .917, .318), (.873, .129, .045))
    model.box(ivory, (0., .978, .307), (.903, .030, .076))
    return model


def craft(folder):
    model = Model("market161-craft", folder)
    ash = mapped(model, "Scraped pale ash", "ash", metallic=0.)
    indigo = mapped(model, "Faded indigo frame", "indigo", metallic=0.)
    twill = mapped(model, "Indigo herringbone canvas", "twill", metallic=0.)
    dark = model.material("Padded feet and drawer shadows", (.087, .108, .12), .84)
    brass = model.material("Brass tacks and hasps", (.49, .32, .14), .54, .56)
    sign = plate(model, folder, "MAKERS", (48, 73, 96), (231, 222, 193))

    floor_frame(model, indigo, dark, ash, leg=.054, shelf_z=.041, shelf_depth=.417)
    worktop(model, ash)
    # Shallow sewn folds hang from a pinned ash rail beneath the working surface.
    widths = (-.365, -.297, -.232, -.162, -.089, 0., .089, .162, .232, .297, .365)
    for index, (left, right) in enumerate(zip(widths, widths[1:])):
        z0 = -.327 - (index % 2) * .018
        z1 = -.327 - ((index + 1) % 2) * .018
        low = .398 + .006 * cos(index * 1.3)
        model.quad(twill, [(right, low, z1), (left, low, z0),
                           (left, .737, z0), (right, .737, z1)],
                   (index / 10, 0., (index + 1) / 10, 1.))
    model.box(twill, (0., .577, -.323), (.733, .344, .009))
    model.box(ash, (0., .749, -.345), (.798, .028, .025))
    for x in (-.348, -.174, .174, .348):
        bolt(model, brass, x, .749, -.358)
    model.box(indigo, (0., .634, -.353), (.381, .112, .019))
    front_card(model, sign, 0., .635, -.363, .356, .088)
    # Stepped ash ledge and stretcher stop short of the flat stock deck.
    for x in (-.296, .296):
        model.box(indigo, (x, .916, .265), (.036, .132, .119))
        model.box(ash, (x, .977, .283), (.053, .253, .037))
    model.box(ash, (0., .931, .222), (.653, .027, .182))
    model.box(ash, (0., 1.041, .280), (.682, .027, .119))
    model.box(indigo, (0., 1.103, .286), (.650, .020, .043))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    destination = parser.parse_args().output
    destination.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="market-stalls-") as temporary:
        folder = Path(temporary)
        bake(folder)
        for fixture in (produce, pantry, craft):
            fixture(folder).write(destination)


if __name__ == "__main__":
    main()
