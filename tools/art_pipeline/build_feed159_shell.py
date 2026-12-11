"""Build repeatable feed mill shell finishes and a floor-origin roof exhaust.

Use one metre per texture repeat. Material0 is vertical siding, Material1
is standing-seam roof steel. Put U across the ribs or standing seams.
"""

from argparse import ArgumentParser
from math import cos, exp, sin, tau
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_grain158_elevator import smooth_zinc
from build_parlor_seating import circle_part
from build_workshop157_bench import finish, mapped


def siding(x, y):
    u, v = tau * x / 256, tau * y / 128
    rib = cos(5 * u)
    runoff = .14 * cos(9 * u + sin(v)) + .09 * cos(17 * u - 2 * v)
    chips = .13 * sin(11 * u + 7 * v) * cos(19 * u - 5 * v)
    return .76 * rib + .17 * cos(10 * u) + runoff + chips


def roof(x, y):
    u, v = tau * x / 256, tau * y / 128
    seam = ((2 * x / 256 + .5) % 1) - .5
    rib = 1.4 * exp(-((seam - .017) * 34) ** 2)
    crease = .76 * exp(-((seam + .019) * 31) ** 2)
    patina = .12 * cos(5 * u + 3 * v) + .16 * cos(14 * u - 2 * v)
    return rib - crease + patina


def textures(folder):
    finish(folder, "feed-siding", (135, 153, 152), siding, 1.30, 181, 52, 159044)
    finish(folder, "feed-roof", (86, 99, 103), roof, 1.07, 162, 94, 159045)
    finish(folder, "feed-vent", (166, 174, 165), smooth_zinc, .11, 145, 183, 159046)


def shell_finishes(folder):
    m = Model("feed159-shell-finishes", folder)
    sides = mapped(m, "Vertical ribbed blue-grey steel siding", "feed-siding", metallic=1.)
    top = mapped(m, "Charcoal standing seam roof steel", "feed-roof", metallic=1.)
    m.quad(sides, [(.5, 0., -.5), (-.5, 0., -.5), (-.5, 1., -.5), (.5, 1., -.5)])
    m.quad(top, [(-.5, 0., .5), (.5, 0., .5), (.5, 0., -.5), (-.5, 0., -.5)])
    return m


def exhaust(folder):
    m = Model("feed159-exhaust", folder)
    zinc = mapped(m, "Weathered galvanized cowl", "feed-vent", metallic=1.)
    frame = m.material("Blue painted roof flashing", (.21, .27, .29), .67, .41)
    grille = m.material("Black grille and weather gasket", (.064, .080, .081), .85, .22)
    m.box(grille, (0., .015, 0.), (.862, .030, .830))
    m.box(zinc, (0., .043, 0.), (.832, .034, .807))
    m.box(frame, (0., .122, 0.), (.650, .140, .624))
    m.box(zinc, (0., .205, 0.), (.696, .049, .671))
    circle_part(m, grille, (0., 0., 0.), ((.228, .275, .275), (.347, .275, .275),
                 (.411, .247, .247)), 20)
    for i in range(12):
        angle = tau * i / 12
        x, z = .276 * cos(angle), .276 * sin(angle)
        m.box(frame, (x, .332, z), (.040, .201, .040))
    circle_part(m, zinc, (0., 0., 0.), ((.409, .349, .349), (.448, .368, .368),
                 (.524, .283, .283), (.557, .179, .179), (.566, .112, .112)), 24)
    circle_part(m, frame, (0., 0., 0.), ((.552, .124, .124), (.574, .117, .117),
                 (.581, .092, .092)), 20)
    for x in (-.369, .369):
        for z in (-.354, .354):
            circle_part(m, frame, (x, 0., z), ((.060, .023, .023), (.078, .021, .021)), 6)
    return m


def repeat_textures(document):
    document["samplers"][0].update(wrapS=10497, wrapT=10497)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="feed-mill-shell-") as temporary:
        folder = Path(temporary)
        textures(folder)
        shell_finishes(folder).write(output, configure_scene=repeat_textures)
        exhaust(folder).write(output)


if __name__ == "__main__":
    main()
