"""Build original empty retail reserve carriers with measured stock planes."""

from argparse import ArgumentParser
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_industrial123_racks import channel, texture


DECKS = (0.250, 0.780, 1.310)
CRATE_DECKS = (0.235, 0.770)
CLEAR_WIDTH = 0.740
CLEAR_DEPTH = 0.420
POST_X, POST_Z = .403, .252


def finish_maps(folder):
    for index, (name, color, mode) in enumerate((
        ("ash", (158, 122, 79), "wood"),
        ("pine", (167, 139, 90), "wood"),
        ("cream", (198, 199, 172), "enamel"),
        ("green", (71, 114, 93), "enamel"),
        ("blue", (72, 86, 104), "metal"),
        ("zinc", (128, 142, 146), "metal"),
    )):
        texture(folder, name + ".jpg", color, mode, 125501 + index)
    rng = Random(125542)
    for name, rough, metal in (
        ("oak-arm.png", 144, 0), ("enamel-arm.png", 99, 32), ("steel-arm.png", 120, 159)
    ):
        packed = Image.new("RGB", (160, 108))
        for y in range(packed.height):
            for x in range(packed.width):
                rubbed = 6 * sin(x / 21 + y / 18) + 3 * cos(y / 9)
                scuff = rng.randrange(-6, 7)
                edge = int(min(x, y, packed.width - 1 - x, packed.height - 1 - y) < 3)
                packed.putpixel((x, y), (255 - edge * 11, round(rough + rubbed + scuff), metal))
        packed.save(folder / name)


def finish(model, name, path, arm, roughness, metallic):
    return model.material(name, (1, 1, 1), roughness, metallic, base=path + ".jpg", arm=arm)


def nameplate(model, edge, paper, y, x):
    # The clipped pale card carries no fictitious receipt or inventory.
    model.box(edge, (x, y, -.269), (.135, .043, .012))
    model.box(paper, (x, y + .002, -.277), (.104, .027, .004))


def deck(model, stock, rail, y, *, depth=CLEAR_DEPTH + .080):
    # A continuous 0.74 m × 0.42 m loading rectangle in every carrier.
    model.box(stock, (0, y - .019, 0), (CLEAR_WIDTH + .100, .038, depth))
    for z in (-.247, .247):
        model.box(rail, (0, y - .052, z), (.811, .051, .037))


def posts(model, frame, foot, height):
    for x in (-POST_X, POST_X):
        for z in (-POST_Z, POST_Z):
            model.box(frame, (x, height / 2 + .011, z), (.052, height - .022, .059))
            model.box(foot, (x, .012, z), (.082, .024, .088))


def dry_rack(folder):
    model = Model("retail125-reserve-dry", folder)
    wood = finish(model, "Open-pore oak shelves", "ash", "oak-arm.png", .94, 0.)
    enamel = finish(model, "Warm enamel shelf edging", "cream", "enamel-arm.png", .91, .26)
    dark = model.material("Recessed scuff shoe", (.096, .125, .115), .71)
    tab = model.material("Dark green card clamp", (.198, .341, .282), .53, .11)
    paper = model.material("Off-white blank cards", (.79, .76, .61), .82)

    posts(model, wood, dark, 1.586)
    for level, y in enumerate(DECKS):
        deck(model, wood, enamel, y)
        nameplate(model, tab, paper, y - .048, -.206 if level % 2 == 0 else .190)
        for x in (-.411, .411):
            for z in (-.158, 0, .158):
                # Three open oak fins keep soft parcels from slipping off the sides.
                model.box(wood, (x, y + .058, z), (.031, .128, .105))
            model.box(enamel, (x, y + .115, 0), (.037, .021, .430))
        model.box(wood, (0, y + .070, .258), (.795, .061, .026))
    model.box(enamel, (0, 1.520, .252), (.852, .084, .047))
    for x in (-.406, .406):
        model.box(enamel, (x, 1.582, 0), (.058, .027, .541))
    return model


def produce_rack(folder):
    model = Model("retail125-reserve-produce", folder)
    wood = finish(model, "Warm slatted pine crate", "pine", "oak-arm.png", .95, 0.)
    green = finish(model, "Old green enamel base", "green", "enamel-arm.png", .98, .25)
    steel = model.material("Pressed zinc angle", (.45, .51, .45), .50, .53)
    amber = model.material("Ochre reusable crate clips", (.68, .48, .22), .57)
    feet = model.material("Vulcanized foot caps", (.079, .111, .081), .81)

    posts(model, green, feet, .976)
    for y in CRATE_DECKS:
        deck(model, wood, green, y)
        model.box(green, (0, y + .016, -.255), (.815, .054, .034))
        model.box(amber, (-.183, y + .017, -.277), (.149, .039, .011))
        # The sides rise toward the back but the working floor stays level.
        # Separate pine slats leave open ventilation slots.
        for x in (-.405, .405):
            for i in range(5):
                z = -.193 + .095 * i
                high = .066 + .025 * i
                model.box(wood, (x, y + high / 2, z), (.050, high, .067))
            rod(model, green, (x, y + .065, -.229), (x, y + .187, .246),
                .019, .019, 8)
            model.box(steel, (x, y - .028, .258), (.051, .043, .032))
        for dy in (.042, .116):
            model.box(wood, (0, y + dy, .260), (.818, .050, .031))
    model.box(green, (0, .970, .246), (.833, .047, .038))
    return model


def hardware_rack(folder):
    model = Model("retail125-reserve-hardware", folder)
    steel = finish(model, "Brushed steel load decks", "zinc", "steel-arm.png", .84, .82)
    frame = finish(model, "Blue-grey channel uprights", "blue", "enamel-arm.png", .94, .31)
    orange = model.material("Wear-resistant orange rail", (.68, .315, .112), .55, .19)
    rubber = model.material("Road-dust impact shoes", (.064, .086, .090), .80)
    tab = model.material("Blackened label mount", (.091, .127, .134), .64, .26)
    paper = model.material("Green-grey parts tags", (.62, .70, .60), .70)
    height = 1.624

    for x in (-POST_X, POST_X):
        for z in (-POST_Z, POST_Z):
            channel(model, frame, x, z, height - .013, 1 if x > 0 else -1)
            model.box(rubber, (x, .019, z), (.082, .038, .088))
            model.box(steel, (x, height - .011, z), (.053, .022, .051))
        model.box(orange, (x, .116, -.263), (.068, .164, .059))
        for sign in (-1, 1):
            rod(model, tab, (x, .271, sign * .238), (x, .736, -sign * .230),
                .009, .009, 8)
    for index, y in enumerate(DECKS):
        deck(model, steel, orange, y)
        nameplate(model, tab, paper, y - .046, .208 if index == 0 else -.193)
        model.box(frame, (0, y + .047, .260), (.802, .067, .027))
        for x in (-.398, .398):
            model.box(steel, (x, y + .036, .009), (.030, .058, .426))
    for sign in (-1, 1):
        rod(model, tab, (sign * .401, .152, .277), (-sign * .401, 1.543, .277),
            .011, .011, 10)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="retail-reserve-materials-") as temp:
        folder = Path(temp)
        finish_maps(folder)
        for build in (dry_rack, produce_rack, hardware_rack):
            build(folder).write(output)


if __name__ == "__main__":
    main()