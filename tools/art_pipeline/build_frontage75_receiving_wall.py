"""Build a 1990s-style receiving bay sign and hooded wall light.

The pivot is the wall-cell centre projected to ground height. The mounting
plane is Z=0 and the frontage faces -Z. Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_frontage75_receiving_wall.py
"""

from argparse import ArgumentParser
from math import cos, hypot, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT


ASSET = "frontage75-receiving-wall"


def make_textures(folder):
    rng = Random(7501)
    colors = {
        "plate": ((34, 52, 54), (38, 59, 59)),
        "hood": ((53, 67, 62), (68, 83, 76)),
    }
    for material, (shadow, highlight) in colors.items():
        size = (640, 330) if material == "plate" else (192, 144)
        image = Image.new("RGB", size)
        width, height = size
        pixels = image.load()
        for y in range(height):
            for x in range(width):
                fine_grain = rng.randrange(-5, 6)
                cloud = 0.56 + 0.26 * sin(x / 77 + sin(y / 29))
                pixels[x, y] = tuple(
                    round(low + (high - low) * cloud) + fine_grain
                    for low, high in zip(shadow, highlight, strict=True)
                )
        draw = ImageDraw.Draw(image)
        if material == "plate":
            border = (182, 144, 73)
            letter = (239, 224, 183)
            draw.rectangle((11, 11, 628, 318), outline=border, width=5)
            draw.line((39, 174, 601, 174), fill=border, width=5)
            draw.rectangle((43, 194, 191, 292), fill=(191, 151, 79))
            draw.text((320, 99), "RECEIVING", font=ImageFont.load_default(size=96),
                      fill=letter, stroke_width=1, anchor="mm")
            draw.text((117, 245), "01", font=ImageFont.load_default(size=78),
                      fill=(32, 46, 47), anchor="mm")
            draw.text((219, 228), "SERVICE BAY", font=ImageFont.load_default(size=46),
                      fill=letter, anchor="lm")
            draw.line((219, 267, 589, 267), fill=(106, 125, 115), width=3)
        for _ in range(125):
            x, y = rng.randrange(width), rng.randrange(height)
            cap = 12 if material == "hood" else 6
            end = min(width - 1, x + rng.randrange(1, cap))
            if material == "hood" or x < 26 or x > 614 or y < 30 or y > 300:
                draw.line((x, y, end, y + 1), fill=highlight)
        image.save(folder / f"{material}.jpg", quality=93, subsampling=0)


def plate_outline(model, mat):
    """Return the mounting plate's bevel to the wall plane."""
    outline = [(0.384, 1.34), (-0.384, 1.34), (-0.405, 1.361), (-0.405, 1.733),
               (-0.384, 1.754), (0.384, 1.754), (0.405, 1.733), (0.405, 1.361)]
    inset = [(x * 0.98, 1.547 + (y - 1.547) * 0.97) for x, y in outline]
    profile = [outline, outline, inset]
    depths = [0.0, -0.019, -0.028]
    for outer, inner, rear, front in zip(profile, profile[1:], depths, depths[1:]):
        for i, (x, y) in enumerate(outer):
            j = (i + 1) % len(outer)
            model.quad(mat, [(x, y, rear), (*outer[j], rear),
                             (*inner[j], front), (*inner[i], front)])


def face(model, mat, left, right, low, high, near):
    model.quad(mat, [(right, low, near), (left, low, near),
                     (left, high, near), (right, high, near)])


def bent_conduit(model, mat, centres, radius):
    loops = []
    for i, (x, y, z) in enumerate(centres):
        before = centres[max(0, i - 1)]
        after = centres[min(i + 1, len(centres) - 1)]
        dx, dy = after[0] - before[0], after[1] - before[1]
        length = hypot(dx, dy)
        loop = []
        for j in range(8):
            angle = tau * j / 8
            offset = radius * sin(angle) / length
            loop.append((x - dy * offset, y + dx * offset, z + radius * cos(angle)))
        loops.append(loop)
    for lower, upper in zip(loops, loops[1:]):
        for i in range(8):
            j = (i + 1) % 8
            model.quad(mat, [lower[i], upper[i], upper[j], lower[j]])


def spun_hood(model, shell, rolled_edge, reflector, lens):
    x, z = 0.267, -0.096
    sides = 12

    def rim(y, radius_x, radius_z):
        return [(x + radius_x * cos(tau * i / sides), y,
                 z + radius_z * sin(tau * i / sides)) for i in range(sides)]

    def bridge(mat, lower, upper, *, inward=False):
        for i in range(sides):
            j = (i + 1) % sides
            points = [lower[i], upper[i], upper[j], lower[j]]
            model.quad(mat, points[::-1] if inward else points)

    foot = rim(2.278, 0.106, 0.082)
    flared = rim(2.291, 0.116, 0.079)
    slope = rim(2.327, 0.091, 0.061)
    neck = rim(2.383, 0.036, 0.030)
    opening = rim(2.278, 0.096, 0.073)
    diffuser = rim(2.312, 0.067, 0.047)
    bridge(rolled_edge, foot, flared)
    bridge(shell, flared, slope)
    bridge(shell, slope, neck)
    bridge(rolled_edge, foot, opening, inward=True)
    bridge(reflector, opening, diffuser, inward=True)

    for i in range(0, sides, 2):
        model.quad(lens, [(x, 2.312, z), diffuser[i],
                          diffuser[i + 1], diffuser[(i + 2) % sides]])


def receiving_wall(folder):
    model = Model(ASSET, folder)
    rim = model.material("Rolled dark bronze plate edges", (0.195, 0.155, 0.099), 0.71, 0.31)
    enamel = model.material("Printed receiving-bay enamel", (1, 1, 1), 0.72, base="plate.jpg")
    hood = model.material("Aged green porcelain enamel", (1, 1, 1), 0.56, 0.11, base="hood.jpg")
    steel = model.material("Dark galvanised conduit and connectors", (0.29, 0.32, 0.30), 0.61, 0.46)
    screw = model.material("Old zinc sign fixings", (0.51, 0.48, 0.39), 0.47, 0.51)
    slot = model.material("Recessed screw slots", (0.067, 0.070, 0.061), 0.83)
    reflector = model.material("Ivory lamp reflector", (0.71, 0.64, 0.46), 0.48, 0.10)
    lens = model.material("Warm prismatic lamp diffuser", (0.91, 0.61, 0.24), 0.41)
    model.materials[lens]["emissiveFactor"] = [0.24, 0.128, 0.041]

    plate_outline(model, rim)
    face(model, rim, -0.397, 0.397, 1.346, 1.748, -0.028)
    face(model, enamel, -0.386, 0.386, 1.358, 1.736, -0.029)
    for x in (-0.365, 0.365):
        for y in (1.380, 1.714):
            model.box(screw, (x, y, -0.033), (0.016, 0.016, 0.007))
            face(model, slot, x - 0.006, x + 0.006, y - 0.001, y + 0.001, -0.037)

    model.box(steel, (-0.231, 1.911, -0.020), (0.093, 0.123, 0.040))
    face(model, hood, -0.271, -0.191, 1.855, 1.967, -0.041)
    model.box(screw, (-0.231, 1.856, -0.044), (0.022, 0.009, 0.012))
    bent_conduit(model, steel, [
        (-0.231, 1.968, -0.023), (-0.231, 2.318, -0.023),
        (-0.221, 2.352, -0.023), (-0.195, 2.375, -0.023),
        (-0.160, 2.381, -0.023), (0.233, 2.381, -0.023),
    ], 0.011)
    for x, y, vertical in [(-0.231, 2.117, True), (-0.231, 2.293, True),
                           (0.071, 2.381, False)]:
        width, height = (0.054, 0.024) if vertical else (0.022, 0.050)
        model.box(screw, (x, y, -0.015), (width, height, 0.030))

    model.box(steel, (0.252, 2.388, -0.016), (0.117, 0.084, 0.032))
    model.box(steel, (0.267, 2.389, -0.068), (0.053, 0.048, 0.108))
    spun_hood(model, hood, rim, reflector, lens)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="frontage75-") as temporary:
        folder = Path(temporary)
        make_textures(folder)
        receiving_wall(folder).write(args.output)


if __name__ == "__main__":
    main()
