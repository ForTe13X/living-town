"""Build the shop's empty timber and metal island display in metre scale.

The floor is Y=0. The ticket channels face local -Z, and the two visible
decks provide flat, centred stock supports at Y=.420/.960.
"""

from argparse import ArgumentParser
from itertools import pairwise
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_grocer164_fixtures import round_corners
from build_retail154_sales import DECK_Y, audit, finish, surface_maps
from build_workshop157_bench import enamel, finish as bake_finish, mapped


NAME = "retail203-island-display"


def shelf(model, timber, edge, height, width, depth, thickness):
    """A continuous deck with a timber lipping and real eased upper edges."""
    w = width / 2
    d = depth / 2

    def corners(y, inset):
        return (
            (-w + inset, y, d - inset), (w - inset, y, d - inset),
            (w - inset, y, -d + inset), (-w + inset, y, -d + inset),
        )

    bottom = height - thickness
    rings = (
        corners(bottom, .005), corners(bottom + .005, 0),
        corners(height - .008, 0), corners(height, .008),
    )
    for lower, upper in pairwise(rings):
        for i in range(4):
            j = (i + 1) % 4
            model.quad(edge, (lower[i], lower[j], upper[j], upper[i]))
    model.quad(edge, tuple(reversed(rings[0])))
    model.quad(timber, rings[-1])


def island(folder):
    model = Model(NAME, folder)
    ash = finish(model, "Honey-stained ash stock decks", "island-ash")
    band = finish(model, "Solid ash lipping and plinth", "island-lipping")
    steel = mapped(model, "Muted blue-grey powder-coated steel", "island-steel", metallic=1.)
    hardware = model.material("Brushed nickel brackets and rivets", (.264, .287, .268), .53, .64)
    black = model.material("Dark rubber footing and channel liner", (.040, .045, .042), .82)
    trim = model.material("Soft grey anodized ticket channels", (.325, .345, .313), .56, .48)

    round_corners(model, black, (0, .019, 0), (.696, .038, .414), .022)
    round_corners(model, band, (0, .109, 0), (.764, .150, .470), .021)
    round_corners(model, ash, (0, .189, 0), (.792, .025, .486), .019)
    for z in (-.237, .237):
        model.box(ash, (0, .106, z), (.642, .096, .010))

    # The frame ties into the plinth, with the posts set beyond stock width.
    for x in (-.349, .349):
        for z in (-.163, .163):
            round_corners(model, hardware, (x, .204, z), (.059, .012, .071), .008)
            round_corners(model, steel, (x, .563, z), (.042, .718, .047), .005)
        for y, z, length in ((.348, .177, .415), (.899, .166, .376)):
            model.box(steel, (x, y, 0), (.047, .029, length))
            model.box(hardware, (x, y + .004, -z), (.033, .020, .011))
    for y, z in ((.351, .212), (.902, .157)):
        for side in (-1, 1):
            model.box(steel, (0, y, side * z), (.710, .025, .028))

    for height, width, depth, thickness in (
        (DECK_Y[0], .826, .534, .058),
        (DECK_Y[1], .771, .438, .047),
    ):
        shelf(model, ash, band, height, width, depth, thickness)
        # These channels face the aisle and sit below the load plane.
        front = -depth / 2
        model.box(trim, (0, height - .024, front - .007), (.456, .027, .014))
        model.box(black, (0, height - .024, front - .015), (.424, .012, .003))
        for x in (-.239, .239):
            model.box(hardware, (x, height - .024, front - .006), (.014, .017, .013))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path, help="Write the stock-fit and mesh receipt.")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)

    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        surface_maps(folder, "island-ash", (163, 124, 84), 184)
        surface_maps(folder, "island-lipping", (133, 94, 58), 177)
        bake_finish(folder, "island-steel", (78, 103, 101), enamel, .09, 147, 32, 203092)
        island(folder).write(args.output)

    receipt = audit(args.output / f"{NAME}.glb")
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
