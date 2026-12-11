"""Build the reusable produce lug held by a grocery stock clerk."""

from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_market162_equipment import molded
from build_retail154_sales import front_card, label
from build_workshop157_bench import finish, mapped


def lug(folder):
    finish(folder, "lug-ochre", (179, 118, 53), molded, .19, 156, 0, 1651)
    model = Model("grocer165-produce-lug", folder)
    shell = mapped(model, "Textured ochre HDPE", "lug-ochre", metallic=0.)
    edge = model.material("Worn molded edge", (.61, .37, .15), .61)
    inset = model.material("Recessed brown molded web", (.31, .15, .05), .73)
    tag = label(model, folder, "Returnable lug label", "RETURNABLE", (50, 39, 25), (217, 201, 155))

    # Broad feet and a recessed open floor. Fruit sits on the .034 m load plane.
    for x in (-.176, .176):
        for z in (-.092, .092):
            model.box(inset, (x, .008, z), (.062, .016, .061))
    model.box(shell, (0., .025, 0.), (.407, .018, .236))
    for x in (-.204, .204):
        for z in (-.115, .115):
            model.box(shell, (x, .096, z), (.036, .144, .038))

    for z in (-.124, .124):
        model.box(edge, (0., .159, z), (.444, .030, .020))
        model.box(shell, (0., .051, z), (.424, .038, .020))
        for x in (-.157, -.103, -.051, .0, .051, .103, .157):
            model.box(shell, (x, .110, z), (.015, .083, .017))

    for x in (-.212, .212):
        model.box(edge, (x, .156, 0.), (.020, .036, .247))
        model.box(shell, (x, .054, 0.), (.020, .041, .239))
        # The central opening under the rim leaves a two-finger hook at each end.
        for z in (-.097, -.074, .074, .097):
            model.box(shell, (x, .112, z), (.017, .084, .014))
        model.box(inset, (x, .081, 0.), (.017, .015, .120))

    model.box(shell, (0., .095, -.124), (.118, .067, .018))
    front_card(model, tag, 0., .101, -.134, .108, .028)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    destination = parser.parse_args().output
    destination.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="grocer-lug-") as folder:
        lug(Path(folder)).write(destination)


if __name__ == "__main__":
    main()
