"""Build three original unstocked fittings for one-metre factory workcells."""

from argparse import ArgumentParser
from math import cos, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT


def finish(folder, name, tone, channel, grain):
    rng = Random(channel)
    image = Image.new("RGB", (320, 192))
    for y in range(image.height):
        for x in range(image.width):
            ripple = grain * sin(y * 1.32 + .8 * sin(x / 70))
            wear = 3 * cos(x / 51 + y / 19) + 2 * sin(y / 8) + rng.randrange(-4, 5)
            if min(x, y, image.width - 1 - x, image.height - 1 - y) < 4:
                wear += 7
            image.putpixel((x, y), tuple(round(c + ripple + wear) for c in tone))
    image.save(folder / name, quality=91, subsampling=0)


def across_roller(model, material, y, z, radius, width):
    x = width / 2
    for i in range(16):
        a, b = tau * i / 16, tau * (i + 1) / 16
        ay, by = y + radius * cos(a), y + radius * cos(b)
        az, bz = z + radius * sin(a), z + radius * sin(b)
        model.quad(material, [(-x, ay, az), (-x, by, bz), (x, by, bz), (x, ay, az)])


def uprights(model, frame, foot, *, across, depth, top, steel):
    for x in (-across, across):
        for z in (-depth, depth):
            model.box(foot, (x, .016, z), (.084, .032, .075))
            model.box(frame, (x, top / 2 + .014, z), (.052, top - .011, .052))
            model.box(steel, (x, .043, z), (.059, .018, .059))


def wood(folder):
    model = Model("factory122-board-transfer", folder)
    enamel = model.material("Scuffed teal mill enamel", (1, 1, 1), .58, .20,
                            base="teal.jpg")
    iron = model.material("Cast roller brackets", (.15, .22, .23), .63, .43)
    steel = model.material("Ground steel roller", (.59, .62, .60), .43, .68)
    rubber = model.material("Level adjustable feet", (.047, .061, .059), .83)
    orange = model.material("Powder orange lifting points", (.69, .37, .18), .60)

    uprights(model, enamel, rubber, across=.33, depth=.28, top=.754, steel=steel)
    for x in (-.345, .345):
        model.box(enamel, (x, .765, 0), (.095, .128, .718))
        model.box(iron, (x, .27, 0), (.058, .053, .624))
        model.box(orange, (x, .739, -.364), (.095, .076, .036))
    for z in (-.282, -.142, 0, .142, .282):
        across_roller(model, steel, .799, z, .042, .643)
        for x in (-.338, .338):
            model.box(iron, (x, .800, z), (.045, .091, .090))
            model.box(steel, (x, .849, z), (.032, .012, .031))
    for z in (-.282, .282):
        model.box(enamel, (0, .344, z), (.665, .083, .050))
    model.box(iron, (0, .572, -.282), (.445, .062, .047))
    return model


def textile(folder):
    model = Model("factory122-spool-transfer", folder)
    wood = model.material("Sealed ash textile bench", (1, 1, 1), .57,
                          base="ash.jpg")
    enamel = model.material("Worn sage locating rails", (.29, .42, .36), .56, .15)
    steel = model.material("Brushed metal spool guides", (.54, .59, .56), .47, .58)
    rubber = model.material("Fibre-safe rubber footing", (.065, .089, .074), .88)
    apron = model.material("Dark stained edge grain", (.29, .206, .114), .62)

    uprights(model, wood, rubber, across=.344, depth=.279, top=.74, steel=steel)
    for x in (-.352, .352):
        model.box(apron, (x, .233, 0), (.054, .058, .612))
        model.box(wood, (x, .691, 0), (.059, .104, .633))
    model.box(wood, (0, .748, 0), (.838, .056, .712))
    model.box(apron, (0, .755, -.352), (.829, .046, .023))
    model.box(wood, (0, .280, .027), (.699, .038, .551))
    model.box(enamel, (0, .823, .285), (.773, .103, .111))
    model.box(steel, (0, .890, .294), (.731, .043, .090))
    for x in (-.257, -.084, .089, .262):
        model.box(enamel, (x, .801, .060), (.026, .045, .321))
        model.box(steel, (x, .943, .297), (.026, .080, .028))
    for z in (-.227, .205):
        across_roller(model, steel, .794, z, .024, .669)
        for x in (-.343, .343):
            model.box(apron, (x, .803, z), (.041, .048, .062))
    return model


def food(folder):
    model = Model("factory122-pan-transfer", folder)
    shell = model.material("Brushed food-contact stainless", (1, 1, 1), .46, .42,
                           base="steel.jpg")
    pipe = model.material("Sanitary tube and joins", (.55, .59, .57), .44, .64)
    foot = model.material("Black adjustable levellers", (.059, .072, .071), .82)
    gasket = model.material("Recessed gasket", (.103, .157, .153), .72)
    enamel = model.material("Blue-green insulated grip", (.23, .42, .43), .61)

    uprights(model, pipe, foot, across=.342, depth=.282, top=.808, steel=pipe)
    model.box(shell, (0, .831, 0), (.864, .052, .734))
    model.box(shell, (0, .320, .031), (.731, .032, .562))
    for x in (-.406, .406):
        model.box(gasket, (x, .866, 0), (.021, .024, .695))
        model.box(shell, (x, .881, 0), (.039, .016, .712))
    model.box(shell, (0, .906, .344), (.850, .111, .041))
    model.box(pipe, (0, .964, .344), (.854, .019, .054))
    for z in (-.282, .282):
        model.box(pipe, (0, .262, z), (.696, .046, .049))
    for x in (-.304, .304):
        model.box(pipe, (x, .781, -.344), (.053, .054, .066))
    model.box(enamel, (0, .783, -.366), (.597, .031, .036))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="factory-workcell-fittings-") as temporary:
        folder = Path(temporary)
        finish(folder, "teal.jpg", (53, 101, 97), 12270, 3)
        finish(folder, "ash.jpg", (155, 115, 73), 12271, 11)
        finish(folder, "steel.jpg", (157, 169, 171), 12272, 5)
        for builder in (wood, textile, food):
            builder(folder).write(output)


if __name__ == "__main__":
    main()