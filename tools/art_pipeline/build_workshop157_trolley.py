"""Build an original parts trolley parked on a one-metre workshop support tile.

The quiet caster pose sits on the floor at Y=0. The pull handle and the
open mouths of the moulded parts bins face the worker along local -Z.
"""

from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_nursing_store import wheel
from build_workshop157_bench import enamel, finish, mapped


def tray(model, enamel_mat, zinc, height):
    model.box(enamel_mat, (0., height - .018, 0.), (.736, .036, .479))
    model.box(zinc, (0., height - .001, 0.), (.692, .002, .435))
    for x in (-.361, .361):
        model.box(enamel_mat, (x, height + .017, 0.), (.022, .059, .483))
    model.box(enamel_mat, (0., height + .011, -.233), (.703, .048, .022))
    model.box(enamel_mat, (0., height + .020, .233), (.703, .066, .022))


def bin_shell(model, mat, lip, tag, *, center, base, width, depth):
    x, z = center
    w, d = width * .5, depth * .5
    wall = .012
    slab = .020
    model.box(mat, (x, base + slab * .5, z), (width, slab, depth))
    model.box(mat, (x, base + .065, z + d - wall * .5), (width, .114, wall))
    model.box(mat, (x, base + .032, z - d + wall * .5), (width, .060, wall))
    for side in (-1, 1):
        a = x + side * w
        b = a - side * wall
        outer = [
            (a, base + slab, z - d),
            (a, base + .056, z - d),
            (a, base + .122, z + d),
            (a, base + slab, z + d),
        ]
        inner = [(b, y, k) for _, y, k in outer]
        model.quad(mat, outer if side > 0 else outer[::-1])
        model.quad(mat, inner[::-1] if side > 0 else inner)
        # The angled rim makes the tapered sides readable against the steel tray.
        rod(model, lip, (a - side * wall * .5, base + .056, z - d),
            (a - side * wall * .5, base + .122, z + d), .0075, .0075, 6)
    model.box(lip, (x, base + .047, z - d), (width, .018, .016))
    model.box(tag, (x, base + .035, z - d - .009), (width * .48, .018, .002))


def build(directory):
    model = Model("workshop157-parts-trolley", directory)
    painted = mapped(model, "Ochre powder-coated steel", "ochre", metallic=1.)
    steel = model.material("Brushed zinc tray inserts", (.50, .53, .50), .54, .47)
    dark = model.material("Dark swivel forks", (.098, .112, .105), .63, .34)
    rubber = model.material("Graphite caster tyres and grip", (.048, .058, .054), .85)
    clay = model.material("Oxide red moulded bins", (.44, .105, .061), .74)
    blue = model.material("Slate blue moulded parts bins", (.095, .227, .255), .73)
    tag = model.material("Ivory bin tabs", (.79, .70, .51), .75)
    for x in (-.329, .329):
        for z in (-.194, .194):
            wheel(model, steel, dark, rubber, x, z, .055, 0)
            model.box(painted, (x, .407, z), (.036, .557, .039))
            model.box(steel, (x, .154, z), (.063, .015, .062))
        model.box(steel, (x, .410, .191), (.020, .328, .014))
    model.box(painted, (0., .143, .193), (.686, .045, .051))
    model.box(painted, (0., .143, -.193), (.686, .045, .051))
    for stand in (.239, .693):
        tray(model, painted, steel, stand)
    # Swivel latches on the worker side and a raised, easy-to-see pull handle.
    for x in (-.329, .329):
        model.box(painted, (x, .102, -.251), (.049, .017, .044))
        rod(model, steel, (x, .676, -.191), (x, .793, -.325), .014, .014, 10)
    rod(model, steel, (-.329, .793, -.325), (.329, .793, -.325), .014, .014, 10)
    rod(model, rubber, (-.218, .793, -.325), (.218, .793, -.325), .019, .019, 10)

    bin_shell(model, blue, dark, tag, center=(-.215, .055), base=.693, width=.233, depth=.286)
    for x in (.019, .227):
        bin_shell(model, clay, dark, tag, center=(x, .068), base=.693, width=.184, depth=.247)
    bin_shell(model, blue, dark, tag, center=(0., .011), base=.239, width=.478, depth=.341)
    for x in (-.087, .087):
        model.box(blue, (x, .261, .011), (.011, .042, .312))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="workshop-trolley-") as temporary:
        directory = Path(temporary)
        finish(directory, "ochre", (153, 112, 46), enamel, .11, 148, 42, 157019)
        build(directory).write(output)


if __name__ == "__main__":
    main()
