"""Original indoor recreation fittings and sealed strip-maple sports floor, in metres.

Local -Z faces the public. The backstop's wall is Z=0, with the floor at Y=0.
Floorboards run along texture V, at a 1.824 m repeat across 32 courses.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_ground_soils import SIZE, noise, write_ktx2
from build_library138_surfaces import mips
from build_woodworks import axle, profile_box, turn
from PIL import Image, ImageDraw

MAPLE_PERIOD = 1.824
MODEL_DIR = ROOT / "assets/kits/models"
SURFACE_DIR = ROOT / "assets/kits/surfaces"


def maple():
    """Rotary grade and staggered end joints on a continuous, lightly varnished floor."""
    rng = np.random.default_rng(170311)
    axis = (np.arange(SIZE) + 0.5) / SIZE
    course = (32 * axis).astype(int)
    across = ((32 * axis) % 1)[None, :]
    along = (axis[:, None] + rng.random(32)[course]) % 1
    end = rng.uniform(0.35, 0.65, 32)[course]
    piece = (along >= end).astype(int)
    base, phase, bow, latewood = np.moveaxis(
        rng.uniform(-1, 1, (2, 32, 4))[piece, course], 2, 0
    )
    joints = np.minimum(
        np.minimum(across, 1 - across) / 32, np.minimum(along, 1 - along)
    )
    joints = np.minimum(joints, abs(along - end)) * MAPLE_PERIOD
    seal = np.clip(joints / 0.0028, 0, 1)
    grain = 2 * pi * (2.8 * across + phase + bow * 0.25 * np.sin(2 * pi * along))
    winterwood = np.clip(np.cos(grain) - 0.1, 0, 1) ** 3
    fleck = noise(rng, 104) - 0.5
    tone = 8 * base + 3.2 * latewood - 4.2 * winterwood + 1.4 * fleck - 22 * (1 - seal)
    colour = np.array([207, 178, 133]) + tone[..., None] * [0.90, 1.0, 1.07]
    height = 0.00036 * seal + 0.000042 * base - 0.000015 * winterwood
    roughness = 0.41 + 0.035 * (noise(rng, 15) - 0.5) + 0.07 * (1 - seal)
    return height, colour, roughness


def write_floor(output):
    output.mkdir(parents=True, exist_ok=True)
    material = maple()
    for channel, levels in mips(*material, MAPLE_PERIOD).items():
        name = output / f"recreation170-maple-{channel}.ktx2"
        write_ktx2(
            name, levels, channel == "Diffuse", writer=b"Survival Lab recreation floors"
        )


def rim_point(radius, angle, height):
    return (radius * cos(angle), height, -1.23 + radius * sin(angle))


def backstop(folder):
    m = Model("recreation170-backstop", folder)
    teal = m.material("Deep teal wall carrier", (0.050, 0.236, 0.220), 0.48, 0.24)
    zinc = m.material("Brushed slide arms and pins", (0.47, 0.52, 0.49), 0.41, 0.68)
    bolt = m.material("Darkened mounting hardware", (0.14, 0.16, 0.16), 0.48, 0.50)
    board = m.material("Warm bone composite board", (0.85, 0.85, 0.75), 0.49)
    pad = m.material("Teal moulded edge pad", (0.035, 0.180, 0.166), 0.81)
    target = m.material("Deep green game marks", (0.040, 0.16, 0.15), 0.54)
    orange = m.material("Fired orange hoop enamel", (0.88, 0.176, 0.035), 0.45, 0.14)
    twine = m.material("Braided undyed net", (0.86, 0.84, 0.74), 0.94)

    # The bearing plates finish flush against the wall, with matching outer
    # sleeves, projecting bright slide arms, locking pins and diagonal ties.
    for x in (-0.516, 0.516):
        m.box(teal, (x, 3.60, -0.016), (0.152, 0.824, 0.032))
        for y in (3.247, 3.947):
            for dx in (-0.046, 0.046):
                axle(m, bolt, (x + dx, y, -0.043), 2, 0.023, 0.014, 6)
        for y in (3.29, 3.78):
            m.box(teal, (x, y, -0.234), (0.068, 0.080, 0.447))
            m.box(zinc, (x, y, -0.613), (0.051, 0.060, 0.401))
            axle(m, bolt, (x, y, -0.396), 0, 0.09, 0.016)
        rod(m, teal, (x, 3.269, -0.048), (x, 3.772, -0.787), 0.024, 0.024)
        m.box(teal, (x, 3.514, -0.792), (0.067, 0.736, 0.062))
    for y in (3.29, 3.78):
        m.box(zinc, (0, y, -0.808), (1.080, 0.058, 0.035))
    m.box(board, (0, 3.425, -0.833), (1.80, 1.05, 0.040))
    for x in (-0.857, 0.857):
        m.box(target, (x, 3.431, -0.855), (0.040, 0.974, 0.004))
    for y in (2.961, 3.902):
        m.box(target, (0, y, -0.855), (1.684, 0.040, 0.004))
    for x in (-0.2725, 0.2725):
        m.box(target, (x, 3.274, -0.855), (0.045, 0.450, 0.004))
    for y in (3.0715, 3.4765):
        m.box(target, (0, y, -0.855), (0.508, 0.045, 0.004))
    m.box(pad, (0, 2.91, -0.833), (1.805, 0.065, 0.078))
    for x in (-0.883, 0.883):
        m.box(pad, (x, 3.001, -0.833), (0.040, 0.191, 0.078))
    m.box(orange, (0, 3.033, -0.874), (0.180, 0.154, 0.041))
    m.box(orange, (0, 3.039, -0.948), (0.144, 0.023, 0.136))
    for x in (-0.057, 0.057):
        rod(m, orange, (x, 2.974, -0.880), (x, 3.033, -1.011), 0.010, 0.010)
    # 450 mm clear opening; top of 18 mm tube is exactly 3.05 m above floor.
    section = [
        (0.009 * sin(i * pi / 4), 0.234 + 0.009 * cos(i * pi / 4)) for i in range(9)
    ]
    turn(m, orange, (0, 3.041, -1.23), 1, section, 40)
    layers = (
        (3.034, 0.228),
        (2.932, 0.209),
        (2.812, 0.158),
        (2.694, 0.127),
        (2.624, 0.123),
    )
    for row, ((y, r), (low_y, low_r)) in enumerate(pairwise(layers)):
        for i in range(12):
            angle = (2 * i + row % 2) * pi / 12
            for sign in (-1, 1):
                rod(
                    m,
                    twine,
                    rim_point(r, angle, y),
                    rim_point(low_r, angle + sign * pi / 12, low_y),
                    0.0042,
                    0.0042,
                    5,
                )
    return m


def ball_cart(folder):
    m = Model("recreation170-ball-cart", folder)
    teal = m.material("Baked teal tube enamel", (0.052, 0.26, 0.24), 0.52, 0.25)
    wire = m.material("Galvanised welded wire", (0.45, 0.51, 0.48), 0.44, 0.60)
    bone = m.material("Bone front rails", (0.78, 0.76, 0.61), 0.52, 0.17)
    deck = m.material("Ridged non-slip deck rubber", (0.15, 0.20, 0.19), 0.88)
    tread = m.material("Charcoal swivel tyres and grip", (0.073, 0.088, 0.079), 0.86)
    for x in (-0.392, 0.392):
        for z in (-0.289, 0.289):
            # Swivel stem, pressed fork and hub sit under each corner.
            axle(m, tread, (x, 0.061, z - 0.015), 0, 0.043, 0.061, 16)
            axle(m, wire, (x, 0.061, z - 0.015), 0, 0.059, 0.031, 12)
            for side in (-1, 1):
                dx = x + side * 0.029
                rod(m, wire, (dx, 0.063, z - 0.015), (dx, 0.126, z), 0.010, 0.012, 6)
            m.box(wire, (x, 0.132, z), (0.080, 0.019, 0.064))
            axle(m, wire, (x, 0.156, z), 1, 0.047, 0.021)
            top = 0.855 if z < 0 else 1.015
            rod(m, teal, (x, 0.170, z), (x, top, z), 0.020, 0.020)
        rod(m, teal, (x, 0.855, -0.289), (x, 0.855, 0.289), 0.018, 0.018)
        for zi in range(-3, 4):
            z = 0.073 * zi
            rod(m, wire, (x, 0.221, z), (x, 0.851, z), 0.0048, 0.0048, 6)
        for y in (0.397, 0.512, 0.631, 0.776):
            rod(m, wire, (x, y, -0.290), (x, y, 0.290), 0.006, 0.006, 6)
        rod(m, teal, (x, 1.014, 0.289), (x, 1.014, 0.350), 0.020, 0.020)
    rod(m, teal, (-0.392, 1.014, 0.350), (0.392, 1.014, 0.350), 0.022, 0.022)
    rod(m, tread, (-0.235, 1.014, 0.350), (0.235, 1.014, 0.350), 0.032, 0.032)
    for y in (0.211, 0.421, 0.573, 0.816, 0.938):
        rod(m, wire, (-0.396, y, 0.291), (0.396, y, 0.291), 0.007, 0.007, 6)
    for i in range(-5, 6):
        x = i * 0.069
        rod(m, wire, (x, 0.209, 0.292), (x, 0.938, 0.292), 0.005, 0.005, 6)
    for y in (0.300, 0.690):
        # Both decks support the whole requested 0.72 x 0.52 m load area.
        # The front lip is flush, preserving an open approach at both heights.
        m.box(wire, (0, y - 0.020, 0), (0.795, 0.024, 0.584))
        m.box(deck, (0, y - 0.004, 0), (0.771, 0.008, 0.575))
        for x in (-0.395, 0.395):
            m.box(teal, (x, y - 0.038, 0), (0.030, 0.055, 0.609))
            m.box(teal, (x, y + 0.024, 0), (0.018, 0.062, 0.569))
        m.box(bone, (0, y - 0.022, -0.298), (0.800, 0.044, 0.022))
        m.box(teal, (0, y - 0.048, -0.300), (0.791, 0.012, 0.024))
    return m


def front_card(m, mat, x, y, z, width, height):
    dx, dy = width / 2, height / 2
    m.quad(
        mat,
        [
            (x + dx, y - dy, z),
            (x - dx, y - dy, z),
            (x - dx, y + dy, z),
            (x + dx, y + dy, z),
        ],
    )


def locker(folder):
    m = Model("recreation170-locker", folder)
    steel = m.material("Painted locker body", (0.108, 0.19, 0.177), 0.53, 0.23)
    teal = m.material("Deep teal locker doors", (0.068, 0.292, 0.257), 0.50, 0.19)
    bone = m.material("Contrasting bone door rail", (0.76, 0.755, 0.630), 0.50, 0.15)
    shadow = m.material(
        "Recessed vents, seams and handles", (0.037, 0.081, 0.075), 0.75
    )
    zinc = m.material("Brushed latch and hinge", (0.53, 0.55, 0.50), 0.37, 0.72)
    m.box(shadow, (0, 0.055, 0.010), (0.847, 0.110, 0.407))
    m.box(steel, (0, 0.964, -0.003), (0.926, 1.716, 0.449))
    m.box(bone, (0, 1.803, -0.004), (0.933, 0.036, 0.458))
    for x, low, high, number in (
        (-0.226, 0.146, 1.776, 1),
        (0.226, 0.146, 0.944, 2),
        (0.226, 0.966, 1.776, 3),
    ):
        m.box(shadow, (x, (low + high) / 2, -0.231), (0.446, high - low + 0.011, 0.012))
        m.box(teal, (x, (low + high) / 2, -0.240), (0.426, high - low, 0.017))
        m.box(bone, (x, high - 0.042, -0.253), (0.425, 0.054, 0.010))
        for y in (low + 0.109, high - 0.138):
            axle(m, zinc, (x + 0.205, y, -0.252), 1, 0.077, 0.007)
        # Pressed louvre hoods have physical depth and dark openings underneath.
        for group in (low + 0.073, high - 0.198):
            for i in range(3):
                y = group + i * 0.030
                m.box(shadow, (x, y, -0.250), (0.252, 0.012, 0.004))
                profile_box(
                    m,
                    teal,
                    (x - 0.127, x + 0.127),
                    [
                        (y, -0.260),
                        (y + 0.011, -0.251),
                        (y + 0.011, -0.248),
                        (y, -0.251),
                    ],
                )
        # A hooded lift handle, thumb recess and dial are operable from -Z.
        handle = 0.94 if number == 1 else (low + high) / 2
        xlock = x - 0.142
        m.box(zinc, (xlock, handle, -0.252), (0.079, 0.176, 0.008))
        m.box(shadow, (xlock, handle - 0.010, -0.258), (0.058, 0.123, 0.008))
        axle(m, zinc, (xlock, handle + 0.044, -0.265), 2, 0.020, 0.022, 14)
        axle(m, shadow, (xlock, handle + 0.044, -0.280), 2, 0.014, 0.015, 12)
        m.box(bone, (xlock, handle - 0.038, -0.267), (0.065, 0.021, 0.033))
        for i in range(number):
            m.box(
                zinc,
                (x + 0.119 - i * 0.022, high - 0.042, -0.260),
                (0.010, 0.023, 0.005),
            )
    return m


def counter_inlays(folder):
    # A laminated strip of original maple and a resident-facing reception plate.
    grain = maple()[1].clip(0, 255).astype(np.uint8)
    Image.fromarray(grain[:, 2:15]).transpose(Image.Transpose.ROTATE_90).resize(
        (256, 64)
    ).save(folder / "sealed-edge.png")
    card = Image.new("RGB", (320, 88), (224, 222, 196))
    d = ImageDraw.Draw(card)
    d.rectangle((5, 5, 62, 82), fill=(36, 91, 83))
    d.arc((15, 26, 52, 62), start=18, end=162, fill=(229, 224, 196), width=5)
    d.ellipse((29, 26, 39, 36), fill=(229, 224, 196))
    d.text((78, 17), "CHECK IN", fill=(38, 71, 66), font_size=44)
    card.save(folder / "reception-card.png")


def checkin(folder):
    m = Model("recreation170-checkin", folder)
    teal = m.material("Enamelled check-in casework", (0.047, 0.232, 0.203), 0.51, 0.12)
    timber = m.material(
        "Sealed maple counter edge", (1, 1, 1), 0.48, base="sealed-edge.png"
    )
    bone = m.material("Bone solid-surface transaction top", (0.75, 0.74, 0.63), 0.45)
    dark = m.material("Recessed plinth and reveals", (0.076, 0.124, 0.116), 0.66)
    zinc = m.material("Brushed casework hardware", (0.46, 0.52, 0.50), 0.42, 0.63)
    card = m.material(
        "Enamel reception sign", (1, 1, 1), 0.52, base="reception-card.png"
    )
    # Drawers and stationery cubbies open to staff on the rear (+Z) side.
    m.box(dark, (0, 0.053, -0.011), (0.804, 0.106, 0.569))
    m.box(teal, (0, 0.131, -0.003), (0.895, 0.061, 0.642))
    m.box(teal, (0, 0.526, -0.311), (0.894, 0.736, 0.067))
    for x in (-0.429, 0.429):
        m.box(teal, (x, 0.526, 0.001), (0.037, 0.750, 0.648))
    for y in (0.342, 0.549):
        m.box(timber, (-0.172, y, 0.010), (0.454, 0.027, 0.576))
    m.box(teal, (0.062, 0.526, 0.009), (0.024, 0.752, 0.627))
    m.box(dark, (0.237, 0.522, 0.303), (0.324, 0.723, 0.020))
    for y, h in ((0.301, 0.266), (0.570, 0.24), (0.783, 0.16)):
        m.box(teal, (0.237, y, 0.316), (0.314, h, 0.025))
        for x in (0.185, 0.289):
            m.box(zinc, (x, y + 0.025, 0.337), (0.013, 0.016, 0.028))
        rod(m, zinc, (0.185, y + 0.025, 0.348), (0.289, y + 0.025, 0.348), 0.008, 0.008)
    for i in range(11):
        x = -0.402 + 0.0804 * i
        m.box(teal, (x, 0.478, -0.349), (0.028, 0.606, 0.016))
    m.box(dark, (0, 0.715, -0.362), (0.486, 0.146, 0.017))
    front_card(m, card, 0, 0.715, -0.372, 0.470, 0.130)
    m.box(timber, (0, 0.901, -0.006), (0.948, 0.044, 0.716))
    m.box(bone, (0, 0.936, -0.006), (0.952, 0.028, 0.720))
    return m


def finish_scene(doc):
    if not doc["images"]:
        for name in ("images", "textures", "samplers"):
            doc.pop(name)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--models", type=Path, default=MODEL_DIR)
    parser.add_argument("--surfaces", type=Path, default=SURFACE_DIR)
    args = parser.parse_args()
    args.models.mkdir(parents=True, exist_ok=True)
    write_floor(args.surfaces)
    with TemporaryDirectory(prefix="recreation170-") as tmp:
        folder = Path(tmp)
        counter_inlays(folder)
        for builder in (backstop, ball_cart, locker, checkin):
            builder(folder).write(args.models, configure_scene=finish_scene)


if __name__ == "__main__":
    main()
