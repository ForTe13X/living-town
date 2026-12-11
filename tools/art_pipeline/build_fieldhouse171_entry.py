"""Build the original park fieldhouse porch. Model coordinates are in metres.

The grade origin is the public door tile centre. The wall face is at Z=-0.5,
with the park toward -Z and reserved post tiles at (+/-2, -1).
"""

from argparse import ArgumentParser
from math import cos, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_woodworks import axle, profile_box
from PIL import Image, ImageDraw


def sign_face(folder):
    """Paint open, monoline capitals on a vitreous enamel fascia panel."""
    letters = {
        "F": [[(0, 7), (0, 0), (4, 0)], [(0, 3), (3.3, 3)]],
        "I": [[(0, 0), (3, 0)], [(1.5, 0), (1.5, 7)], [(0, 7), (3, 7)]],
        "E": [[(4, 0), (0, 0), (0, 7), (4, 7)], [(0, 3.2), (3.3, 3.2)]],
        "L": [[(0, 0), (0, 7), (4, 7)]],
        "D": [[(0, 0), (2.9, 0), (4.3, 1.4), (4.3, 5.6), (2.9, 7), (0, 7), (0, 0)]],
        "H": [[(0, 0), (0, 7)], [(4.3, 0), (4.3, 7)], [(0, 3.35), (4.3, 3.35)]],
        "O": [
            [
                (1.2, 0),
                (3.1, 0),
                (4.3, 1.3),
                (4.3, 5.7),
                (3.1, 7),
                (1.2, 7),
                (0, 5.7),
                (0, 1.3),
                (1.2, 0),
            ]
        ],
        "U": [[(0, 0), (0, 5.8), (1.25, 7), (3.05, 7), (4.3, 5.8), (4.3, 0)]],
        "S": [
            [
                (4.1, 0.5),
                (3.2, 0),
                (1.1, 0),
                (0, 1.1),
                (0, 2.5),
                (1.0, 3.35),
                (3.2, 3.65),
                (4.2, 4.5),
                (4.2, 5.9),
                (3.1, 7),
                (1.1, 7),
                (0, 6.45),
            ]
        ],
    }
    image = Image.new("RGB", (1024, 128), (37, 86, 81))
    pen = ImageDraw.Draw(image)
    word = "FIELDHOUSE"
    for index, letter in enumerate(word):
        x = 50 + index * 95
        for stroke in letters[letter]:
            pen.line(
                [(x + 16 * xx, 16 + 13.7 * yy) for xx, yy in stroke],
                fill=(248, 234, 197),
                width=10,
                joint="curve",
            )
    image.save(folder / "entry-type.png")


def soffit_grain(folder):
    rng = Random(17101)
    image = Image.new("RGB", (256, 32))
    for y in range(32):
        for x in range(256):
            tone = 4.1 * cos(y * 0.78 + 1.2 * sin(x / 57)) + 2.6 * sin(
                y * 1.35 + x / 77
            )
            tone += rng.uniform(-2, 2)
            image.putpixel((x, y), tuple(round(c + tone) for c in (182, 146, 96)))
    image.save(folder / "porch-timber.png")


def entry(folder):
    m = Model("fieldhouse171-entry", folder)
    steel = m.material("Deep teal structural steel", (0.042, 0.194, 0.177), 0.51, 0.27)
    zinc = m.material("Zinc-coated pins and ferrules", (0.50, 0.54, 0.51), 0.39, 0.67)
    fascia = m.material("Sand folded-metal fascia", (0.72, 0.66, 0.50), 0.49, 0.21)
    roof = m.material(
        "Patinated green standing-seam roof", (0.19, 0.34, 0.32), 0.61, 0.31
    )
    fold = m.material("Standing seam caps", (0.24, 0.40, 0.37), 0.49, 0.38)
    wood = m.material(
        "Sealed timber soffit slats", (1, 1, 1), 0.62, base="porch-timber.png"
    )
    shoe = m.material("Precast concrete post plinths", (0.44, 0.45, 0.40), 0.84)
    shadow = m.material("Flashing and shadow reveals", (0.065, 0.097, 0.09), 0.65, 0.41)
    sign = m.material("Enamel FIELDHOUSE sign", (1, 1, 1), 0.46, base="entry-type.png")

    for x in (-2.0, 2.0):
        # Concrete curb, steel baseplate and four anchor nuts on a single blocker.
        m.box(shoe, (x, 0.060, -1.10), (0.315, 0.120, 0.310))
        m.box(shadow, (x, 0.128, -1.10), (0.262, 0.016, 0.252))
        m.box(steel, (x, 0.152, -1.10), (0.238, 0.032, 0.231))
        for dx in (-0.086, 0.086):
            for dz in (-0.079, 0.079):
                axle(m, zinc, (x + dx, 0.181, -1.10 + dz), 1, 0.025, 0.017, 6)
        m.box(steel, (x, 1.349, -1.10), (0.128, 2.368, 0.142))
        m.box(zinc, (x, 0.305, -1.10), (0.131, 0.022, 0.145))
        m.box(steel, (x, 2.544, -1.10), (0.228, 0.042, 0.208))
        profile_box(
            m,
            steel,
            (x - 0.070, x + 0.070),
            [(2.532, -1.55), (2.536, -0.497), (2.699, -0.497), (2.664, -1.55)],
        )
        # Short knee brace under the rafter and the bolted wall ledger.
        rod(m, steel, (x, 2.245, -1.106), (x, 2.56, -1.423), 0.030, 0.030)
        m.box(steel, (x, 2.636, -0.504), (0.19, 0.25, 0.032))
        for dx in (-0.063, 0.063):
            axle(m, zinc, (x + dx, 2.723, -0.529), 2, 0.022, 0.014, 6)

    # A pair of edge beams carries slats and the shallow, outward roof fall.
    m.box(shadow, (0, 2.666, -0.504), (4.516, 0.155, 0.044))
    m.box(steel, (0, 2.596, -1.10), (4.553, 0.121, 0.121))
    for i in range(7):
        z = -0.572 - i * 0.153
        m.box(wood, (0, 2.684 + (z + 0.572) * 0.052, z), (4.521, 0.031, 0.139))
    profile_box(
        m,
        roof,
        (-2.322, 2.322),
        [(2.702, -1.588), (2.758, -0.456), (2.812, -0.456), (2.756, -1.588)],
    )
    for i in range(-5, 6):
        x = i * 0.43
        profile_box(
            m,
            fold,
            (x - 0.010, x + 0.010),
            [(2.752, -1.588), (2.808, -0.456), (2.837, -0.456), (2.781, -1.588)],
        )
    for x in (-2.323, 2.323):
        profile_box(
            m,
            fascia,
            (x - 0.015, x + 0.015),
            [(2.628, -1.599), (2.684, -0.454), (2.817, -0.454), (2.761, -1.599)],
        )
    # Front gutter with end returns; a downpipe runs beside the post rather
    # than across the approaching path.
    profile_box(
        m,
        fascia,
        (-2.332, 2.332),
        [
            (2.622, -1.525),
            (2.622, -1.600),
            (2.753, -1.618),
            (2.753, -1.59),
            (2.65, -1.570),
            (2.65, -1.525),
        ],
    )
    for start, end in [
        ((2.10, 2.643, -1.56), (2.10, 2.509, -1.56)),
        ((2.10, 2.509, -1.56), (2.10, 2.347, -1.111)),
        ((2.10, 2.347, -1.111), (2.10, 0.139, -1.111)),
    ]:
        rod(m, fold, start, end, 0.026, 0.026, 12)
    for y in (0.61, 1.81):
        m.box(steel, (2.077, y, -1.111), (0.094, 0.024, 0.06))
    # A legible double-fold fascia sign is integral to the leading edge.
    m.box(steel, (0, 2.673, -1.595), (2.065, 0.260, 0.045))
    m.quad(
        sign,
        [
            (1.003, 2.558, -1.619),
            (-1.003, 2.558, -1.619),
            (-1.003, 2.788, -1.619),
            (1.003, 2.788, -1.619),
        ],
    )
    for x in (-1.012, 1.012):
        axle(m, zinc, (x, 2.672, -1.620), 2, 0.008, 0.010, 8)
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="fieldhouse171-") as tmp:
        folder = Path(tmp)
        sign_face(folder)
        soffit_grain(folder)
        entry(folder).write(output)


if __name__ == "__main__":
    main()
