"""Build two numbered warehouse frames with an open-bottom weather shelter.

The base guides and curtain keep the shared 2.72 m by 3.00 m clear opening.
The shelter stays ahead of the curtain and outside the clear opening.
Local +Y is up and -Z faces the signed hardstand. Requires Pillow.
"""

from argparse import ArgumentParser
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_works77_loading import ROOT, loading_frame, steel_textures


def fabric(folder):
    rng = Random(105402)
    image = Image.new("RGB", (144, 384))
    surface = image.load()
    for y in range(image.height):
        pleat = 3 * cos(y / 13) + 2 * sin(y / 5.3)
        for x in range(image.width):
            grain = rng.randrange(-4, 5) + 1.7 * sin(0.67 * y + 0.32 * x)
            edge_wear = 6.0 * abs((x - 72) / 72) ** 6
            tone = round(48 + pleat + grain + edge_wear)
            surface[x, y] = (tone - 1, tone + 3, tone + 5)
    image.save(folder / "dock-fabric.jpg", quality=92, subsampling=0)


def plate(folder, number):
    image = Image.new("RGB", (750, 158), (49, 59, 58))
    brush = ImageDraw.Draw(image)
    brush.rectangle((12, 12, 737, 145), outline=(157, 150, 126), width=6)
    brush.rectangle((500, 18, 730, 139), fill=(172, 139, 75))
    label_font = ImageFont.load_default(size=92)
    brush.text((258, 77), "DOCK", fill=(237, 228, 206), anchor="mm", font=label_font)
    brush.text((615, 77), f"{number:02d}", fill=(37, 43, 40), anchor="mm", font=label_font)
    image.save(folder / "label.jpg", quality=93, subsampling=0)


def side_pad(model, fabric_mat, strap, sign):
    # Octagonal wrap with the inner side 20 mm outside the old opening.
    perimeter = [
        (1.380, -.204), (1.593, -.204), (1.621, -.232), (1.621, -.404),
        (1.588, -.460), (1.415, -.460), (1.380, -.415), (1.380, -.253),
    ]
    footprint = [(sign * x, z) for x, z in perimeter[::sign]]
    top = [(x, 3.466, z) for x, z in footprint]
    base = [(x, .430, z) for x, z in footprint]
    for i in range(len(footprint)):
        j = (i + 1) % len(footprint)
        model.quad(fabric_mat, [base[i], base[j], top[j], top[i]])
    for y, sign_y in ((.430, -1), (3.466, 1)):
        center = (sign * 1.498, y, -.337)
        for i in range(0, len(footprint), 2):
            edge = [(x, y, z) for x, z in
                    (footprint[(i + j) % len(footprint)] for j in range(3))]
            model.quad(fabric_mat, [center, *edge[::sign_y]])
    # Tension webbing lies over the face, above the low impact bumper.
    for y in (.542, 1.405, 2.493, 3.285):
        model.box(strap, (sign * 1.500, y, -.463), (.165, .036, .008))


def drip_hood(model, deck, underside):
    # Shared section across the opening with a return at the outside drip edge.
    profile = [
        (3.430, -.491), (3.448, -.519), (3.516, -.519), (3.699, -.131),
        (3.699, .014), (3.588, .014), (3.501, -.224), (3.476, -.399),
    ]
    # Keep the wall return inside the frame while covering both projecting pads.
    def half_width(z):
        return 1.480 + min(.165, max(0., (-z - .245) * .800))

    for i, (y, z) in enumerate(profile):
        h, depth = profile[(i + 1) % len(profile)]
        model.quad(deck if 1 <= i <= 4 else underside, [
            (half_width(z), y, z), (-half_width(z), y, z),
            (-half_width(depth), h, depth), (half_width(depth), h, depth),
        ])
    for sign in (-1, 1):
        for i in range(0, len(profile), 2):
            segment = [profile[(i + j) % len(profile)] for j in range(3)]
            edge = [(sign * half_width(z), y, z) for y, z in segment]
            model.quad(underside, [(sign * half_width(-.29), 3.548, -.29), *edge[::sign]])
    model.box(deck, (0., 3.476, -.522), (3.300, .030, .016))


def dock(folder, number):
    name = f"works105-dock-{number:02d}"
    plate(folder, number)
    model = loading_frame(folder, name=name, bay_number=number)
    curtain = model.material("Padded graphite weather textile", (1, 1, 1), .93, base="dock-fabric.jpg")
    strap = model.material("Dark canvas tension webbing", (.072, .085, .086), .91)
    deck = model.material("Weathered folded steel drip hood", (.192, .226, .222), .69, .32)
    underside = model.material("Treated drip hood returns", (.075, .099, .096), .81, .24)
    for sign in (-1, 1):
        side_pad(model, curtain, strap, sign)
    drip_hood(model, deck, underside)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="works105-docks-") as temporary:
        folder = Path(temporary)
        steel_textures(folder)
        fabric(folder)
        for number in (1, 2):
            dock(folder, number).write(args.output)


if __name__ == "__main__":
    main()
