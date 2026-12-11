"""Build original, fixture-neutral factory and warehouse shelves on shared load planes."""

from argparse import ArgumentParser
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_gallery_fittings import rod


RECEIVING_DECKS = (0.235, 0.770)
TALL_DECKS = (0.250, 0.780, 1.310)
# Four posts and adjustable deck attachments share an 0.89 m by 0.62 m slot.
POST_X = 0.405
POST_Z = 0.258
CLEAR_WIDTH = 0.740
CLEAR_DEPTH = 0.420

# Height, upright finish, deck finish, front beam, label tab.
RACKS = {
    "receiving": (0.944, (78, 115, 124), "diamond", (.35, .40, .39), (.67, .48, .21)),
    "bulk": (1.626, (62, 84, 104), "zinc", (.66, .36, .16), (.29, .51, .50)),
    "timber": (1.577, (92, 107, 73), "pine", (.34, .30, .19), (.62, .47, .21)),
    "textile": (1.590, (167, 176, 154), "ash", (.36, .49, .38), (.42, .53, .55)),
    "food": (1.558, (157, 170, 170), "zinc", (.46, .52, .51), (.30, .48, .45)),
}


def texture(folder, filename, palette, mode, seed):
    rng = Random(seed)
    image = Image.new("RGB", (320, 192))
    for y in range(image.height):
        for x in range(image.width):
            wave = sin(x / 66 + y / 29) + cos(y / 11)
            speck = rng.randrange(-4, 5)
            if mode == "wood":
                feature = 9 * sin((y + 1.2 * sin(x / 31)) * 0.354) + 3 * cos(y * 1.4)
            elif mode == "metal":
                feature = 4 * cos(y * 1.71 + 0.24 * sin(x / 35)) + 2 * sin(y * 3.13)
            else:
                feature = 2.5 * wave + 1.8 * sin(x * 0.74 + y * 1.01)
            rim = 4 if min(x, y, image.width - 1 - x, image.height - 1 - y) < 3 else 0
            value = 2 * wave + speck + rim + feature
            image.putpixel((x, y), tuple(round(c + value) for c in palette))
    image.save(folder / filename, quality=92, subsampling=0)


def materials(model, kind, deck_name, beam, accent):
    deck_style = {
        "diamond": ("Rolled graphite anti-slip deck", 0.75, 0.20),
        "zinc": ("Flattened brushed steel stock plate", 0.61, 0.48),
        "pine": ("Planed pine with marked grain", 0.68, 0.02),
        "ash": ("Sealed ash deck", 0.53, 0.02),
    }
    name, roughness, metallic = deck_style[deck_name]
    frame = ("Brushed stainless uprights", .48, .54) if kind == "food" else (
        "Dimpled powder coat", .59, .24
    )
    return {
        "frame": model.material(frame[0], (1, 1, 1), frame[1], frame[2],
                                base=f"{kind}-frame.jpg"),
        "deck": model.material(name, (1, 1, 1), roughness, metallic, base=f"{deck_name}.jpg"),
        "beam": model.material("Returned steel beams", beam, 0.63, 0.40),
        "steel": model.material("Zinc plated fittings", (.60, .65, .62), 0.48, 0.58),
        "dark": model.material("Graphite feet and glue lines", (.083, .116, .115), 0.83, 0.10),
        "tab": model.material("Location tab", accent, 0.66),
        "paper": model.material("Blank white rack labels", (.81, .79, .70), 0.79),
    }


def channel(model, frame, x, z, height, sign):
    # Two narrow rails and intervening webs leave physically open punched slots.
    for dx in (-.019, .019):
        model.box(frame, (x + dx, height / 2, z), (.013, height, .011))
    bottom, pitch, opening = .075, .089, .040
    while bottom < height:
        top = min(bottom + pitch - opening, height)
        model.box(frame, (x, (bottom + top) / 2, z), (.026, top - bottom, .011))
        bottom += pitch
    model.box(frame, (x, .038, z), (.026, .076, .011))
    # The angle returns past the web, outside the loading rectangle.
    model.box(frame, (x + .023 * sign, height / 2, z - .020),
              (.008, height, .050))


def frame(model, mat, height, kind):
    for sx in (-1, 1):
        for sz in (-1, 1):
            x, z = sx * POST_X, sz * POST_Z
            model.box(mat["dark"], (x, .012, z), (.078, .024, .091))
            if kind == "food":
                rod(model, mat["frame"], (x, .023, z), (x, height - .016, z),
                    .019, .019, 12)
            else:
                channel(model, mat["frame"], x, z, height - .020, sx)
            model.box(mat["steel"], (x, height - .011, z), (.056, .022, .052))
    # Rear X-bracing leaves the picking face open.
    brace_low, brace_high = (.16, .68) if kind == "receiving" else (.21, 1.46)
    for s in (-1, 1):
        rod(model, mat["steel"], (s * .391, brace_low, .283),
            (-s * .391, brace_high, .283), .008, .008, 8)


def deck(model, mat, y, index, kind):
    depth = CLEAR_DEPTH + .072
    # The plate is continuous beneath the stock rectangle. Rails, hardware and
    # decorative relief use the sides, back or fascia below the load plane.
    model.box(mat["deck"], (0, y - .016, 0), (CLEAR_WIDTH + .030, .032, depth))
    for z in (-.258, .258):
        model.box(mat["beam"], (0, y - .048, z), (.812, .064, .033))
        model.box(mat["steel"], (0, y - .083, z), (.792, .008, .026))
    for x in (-.391, .391):
        model.box(mat["beam"], (x, y - .044, 0), (.022, .055, .491))
        for z in (-.258, .258):
            model.box(mat["steel"], (x, y - .041, z), (.028, .027, .018))
    label_x = -.216 if index % 2 == 0 else .188
    model.box(mat["tab"], (label_x, y - .045, -.281), (.150, .043, .016))
    model.box(mat["paper"], (label_x, y - .045, -.290), (.098, .025, .006))
    if kind == "receiving":
        for x in (-.151, .151):
            # Stamped outer grip strips sit in front of the load area.
            for i in range(6):
                model.box(mat["steel"], (x + .018 * i, y + .003, -.228),
                          (.012, .006, .016))
    elif kind == "timber":
        for x in (-.398, .398):
            for z in (-.158, .012, .182):
                model.box(mat["deck"], (x, y - .003, z), (.036, .092, .129))
        model.box(mat["deck"], (0, y + .037, .266), (.794, .051, .022))
    elif kind == "textile":
        for x in (-.397, .397):
            rod(model, mat["steel"], (x, y + .038, -.202), (x, y + .038, .247),
                .010, .010, 10)
        model.box(mat["frame"], (0, y + .052, .264), (.784, .069, .028))
    elif kind == "food":
        for x in (-.394, .394):
            rod(model, mat["steel"], (x, y + .032, -.202), (x, y + .032, .246),
                .014, .014, 12)
        rod(model, mat["steel"], (-.394, y + .047, .266), (.394, y + .047, .266),
            .014, .014, 12)


def rack(folder, kind, spec):
    height, _, deck_name, beam, accent = spec
    model = Model(f"industrial123-rack-{kind}", folder)
    mat = materials(model, kind, deck_name, beam, accent)
    frame(model, mat, height, kind)
    levels = RECEIVING_DECKS if kind == "receiving" else TALL_DECKS
    for index, y in enumerate(levels):
        deck(model, mat, y, index, kind)
    if kind in ("receiving", "bulk"):
        for x in (-POST_X, POST_X):
            model.box(mat["tab"] if kind == "receiving" else mat["beam"],
                      (x, .134, -.275), (.076, .22, .050))
            model.box(mat["steel"], (x, .238, -.275), (.068, .027, .048))
    if kind == "receiving":
        # The low receiving rack has two steel stops and a short rear handle.
        for x in (-.381, .381):
            rod(model, mat["steel"], (x, .786, .266), (x, .893, .266),
                .015, .015, 12)
        rod(model, mat["beam"], (-.381, .893, .266), (.381, .893, .266),
            .019, .019, 12)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="industrial-rack-textures-") as temp:
        folder = Path(temp)
        for index, (kind, spec) in enumerate(RACKS.items()):
            mode = "metal" if kind == "food" else "enamel"
            texture(folder, f"{kind}-frame.jpg", spec[1], mode, 12380 + index)
        texture(folder, "diamond.jpg", (96, 112, 112), "enamel", 12387)
        texture(folder, "zinc.jpg", (145, 155, 151), "metal", 12390)
        texture(folder, "pine.jpg", (165, 125, 80), "wood", 12392)
        texture(folder, "ash.jpg", (153, 136, 104), "wood", 12396)
        for kind, spec in RACKS.items():
            rack(folder, kind, spec).write(output)


if __name__ == "__main__":
    main()