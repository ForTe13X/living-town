"""Build the grocery checkout with an open stock support and a fitted till."""

from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_retail154_sales import finish, front_card, label, surface_maps


def checkout(folder):
    surface_maps(folder, "checkout-ash", (153, 108, 65), 140)
    model = Model("grocer164-checkout", folder)
    wood = finish(model, "Quarter-sawn ash", "checkout-ash")
    panel = model.material("Juniper-painted panel", (.13, .24, .18), .61)
    trim = model.material("Edge and drawer pulls", (.44, .33, .18), .42, .52)
    plinth = model.material("Rubber toe guard", (.065, .083, .071), .79)
    steel = model.material("Satin weighing pan", (.64, .69, .67), .34, .64)
    shell = model.material("Till casing", (.13, .15, .14), .58)
    glass = model.material("Till display", (.28, .42, .35), .35)
    paper = model.material("Uncoated receipt paper", (.89, .85, .71), .82)
    sign = label(model, folder, "Till enamel sign", "CHECKOUT", (240, 228, 192), (38, 61, 45))

    model.box(plinth, (0., .060, .035), (.787, .120, .484))
    model.box(panel, (0., .498, .022), (.827, .760, .537))
    for x in (-.417, .417):
        model.box(wood, (x, .479, .021), (.046, .737, .547))
    for y in (.194, .759):
        model.box(trim, (0., y, -.250), (.812, .021, .014))
    for x in (-.258, .0, .258):
        model.box(panel, (x, .455, -.254), (.235, .444, .022))
        for offset in (-.106, .106):
            model.box(wood, (x + offset, .455, -.266), (.019, .445, .012))
    model.box(wood, (0., .903, .022), (.906, .074, .610))
    model.box(trim, (0., .931, -.282), (.898, .019, .018))
    model.box(trim, (0., .931, .320), (.898, .019, .018))
    model.box(panel, (0., .772, -.271), (.402, .121, .017))
    front_card(model, sign, 0., .772, -.281, .391, .108)
    for x in (-.285, .036, .270):
        model.box(wood, (x, .706, .300), (.201, .150, .022))
        model.box(trim, (x, .726, .320), (.091, .015, .026))

    # The right-hand part of the .940 m worktop stays clear for live goods.
    model.box(shell, (-.235, .984, -.089), (.295, .088, .237))
    model.box(steel, (-.234, 1.037, -.129), (.272, .024, .149))
    model.box(shell, (-.267, 1.094, .077), (.142, .093, .085))
    model.box(glass, (-.267, 1.106, .031), (.107, .044, .009))
    model.box(shell, (-.135, .991, .205), (.124, .101, .125))
    model.box(paper, (-.135, 1.047, .205), (.086, .010, .088))

    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    destination = parser.parse_args().output
    destination.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="grocer-checkout-") as tmp:
        checkout(Path(tmp)).write(destination)


if __name__ == "__main__":
    main()
