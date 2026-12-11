"""Build the metre-grid warehouse screens and their shared bolt-down posts."""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT


def sheet(folder, name, width, height, channel, hazard=False):
    rng = Random(channel)
    image = Image.new("RGB", (width, height))
    for y in range(height):
        for x in range(width):
            a = 2 * sin(x / 19 + sin(y / 8)) + sin(y * 0.67) + rng.randrange(-5, 6)
            if hazard:
                base = (158, 115, 57)
                if (x + 2 * y) % 106 < 27:
                    base = (45, 50, 46)
            else:
                base = (122, 140, 143)
                if min(y, height - 1 - y) < 5:
                    base = (150, 155, 151)
            if rng.randrange(300) == 0:
                base = (97, 102, 98)
            image.putpixel((x, y), tuple(round(v + a) for v in base))
    image.save(folder / name, quality=91, subsampling=0)


def divider(folder):
    model = Model("works121-mesh-panel", folder)
    steel = model.material("Aged galvanized angle", (.34, .40, .41), .59, .56)
    wire = model.material("Welded wire grid", (.28, .34, .35), .53, .59)
    ends = model.material("Ground weld seams", (.47, .50, .47), .56, .50)
    kick = model.material("Scuffed cold-rolled kick plate", (1, 1, 1), .73, .30,
                          base="kick.jpg")

    for s in (-1, 1):
        model.box(steel, (s * .455, .908, 0), (.027, 1.414, .050))
        model.box(ends, (s * .426, .361, -.022), (.055, .029, .008))
        model.box(ends, (s * .426, 1.578, -.022), (.055, .029, .008))
    for height in (.224, .464, 1.606):
        model.box(steel, (0, height, 0), (.930, .029, .050))
    model.box(kick, (0, .344, 0), (.895, .211, .037))
    for x in (-.383, -.202, .202, .383):
        for side in (-1, 1):
            model.box(ends, (x, .421, side * .021), (.019, .019, .007))

    # Space the welded bars so the next room is still readable through the grid.
    # The alternating depth reflects actual perpendicular wire layers.
    for i in range(-7, 8):
        model.box(wire, (i * .0565, 1.030, -.006), (.010, 1.122, .010))
    for i in range(19):
        model.box(wire, (0, .512 + i * .0565, .005), (.892, .010, .010))
    return model


def post(folder, end=False):
    name = "works121-mesh-end-post" if end else "works121-mesh-joint-post"
    model = Model(name, folder)
    primer = model.material("Baked anthracite primer", (.18, .23, .23), .67, .30)
    steel = model.material("Retainer fasteners", (.36, .42, .42), .51, .50)
    gold = model.material("Ochre powder-coated grip", (.73, .49, .17), .50, .13)
    safety = model.material("Oxidised hazard sleeve", (1, 1, 1), .75, .25,
                            base="sleeve.jpg") if end else primer

    model.box(primer, (0, .012, 0), (.146, .024, .192))
    model.box(primer, (0, .817, 0), (.072, 1.602, .073))
    model.box(gold if end else steel, (0, 1.636, 0), (.082, .060, .082))
    model.box(safety, (0, .621, 0), (.079, .475, .080))
    for x in (-.052, .052):
        for z in (-.070, .070):
            model.box(steel, (x, .033, z), (.021, .018, .021))
    for height in (.295, 1.468):
        model.box(steel, (0, height, 0), (.097, .027, .039))
        for side in (-1, 1):
            model.box(steel, (0, height, side * .037), (.023, .023, .012))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="works-warehouse-fittings-") as temp:
        folder = Path(temp)
        sheet(folder, "kick.jpg", 300, 112, 121170)
        sheet(folder, "sleeve.jpg", 96, 275, 121172, hazard=True)
        for model in (divider(folder), post(folder), post(folder, end=True)):
            model.write(output)


if __name__ == "__main__":
    main()