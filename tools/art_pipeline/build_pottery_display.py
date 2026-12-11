"""Original hardware and glazed retail display furniture for the v64 ceramics shop."""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_bank_fittings import veneers
from build_court_props import ROOT, Model
from PIL import Image
from pottery_shop_goods import sale_models


def painted_boards(folder):
    rng = Random(481129)
    image = Image.new("RGB", (320, 300))
    pixels = image.load()
    for y in range(image.height):
        for x in range(image.width):
            # A shallow bead at each joint catches the light against the pale painted pine.
            joint = x % 64
            shading = -26 if joint < 2 else 8 if joint == 2 else 0
            grain = 1.8 * sin(x * 0.39 + 0.7 * sin(y / 97)) + 1.5 * sin(
                x * 0.16 + y / 123
            )
            offset = round(grain + shading + rng.uniform(-2, 2))
            pixels[x, y] = (224 + offset, 224 + offset, 203 + offset)
    image.save(folder / "painted-pine.jpg", quality=95)


def case(folder, low):
    m = Model("pottery-display64-" + ("island" if low else "wall"), folder)
    oak = m.material(
        "Honey oak nosing", (0.87, 0.73, 0.54), 0.54, base="quarter-cut.jpg"
    )
    panel = m.material(
        "Warm chalk painted tongue and groove",
        (1.0, 1.0, 0.96),
        0.72,
        base="painted-pine.jpg",
    )
    cream = m.material("Porcelain enamel shelf liner", (0.91, 0.87, 0.68), 0.52)
    ink = m.material("Petrol blue kick plate", (0.038, 0.12, 0.14), 0.52)
    brass = m.material("Burnished brass ticket clips", (0.55, 0.40, 0.21), 0.39, 0.55)
    paper = m.material("Cream card stock", (0.91, 0.81, 0.56), 0.86)
    tiers = [0.216, 0.584, 0.952] if low else [0.216, 0.584, 0.952, 1.32]
    top = 0.952 if low else 1.676
    back = 0.278 if low else 0.416
    m.box(ink, (0, 0.075, -0.025), (0.958, 0.150, 0.688))
    m.box(oak, (0, 0.157, -0.024), (0.982, 0.061, 0.798))
    # The wall case is stepped, like a plate dresser. The open-sided island has
    # a ledger and braces, so shoppers on either side can read the lower levels.
    if low:
        m.box(panel, (0, 0.161, back), (0.971, 0.085, 0.043))
    else:
        m.box(panel, (0, (0.159 + top) / 2, back), (0.976, top - 0.159, 0.043))
    for x in [-0.474, 0.474]:
        m.box(oak, (x, (top + 0.166) / 2, back - 0.054), (0.043, top - 0.166, 0.095))
    for tier, y in enumerate(tiers):
        front = -0.454 + tier * 0.174
        m.box(cream, (0, y - 0.012, (front + back) / 2), (0.963, 0.024, back - front))
        m.box(oak, (0, y - 0.017, front + 0.006), (0.989, 0.034, 0.023))
        m.box(ink, (0, y - 0.015, front - 0.010), (0.926, 0.012, 0.005))
        for x in [-0.303, 0.243]:
            m.box(brass, (x, y - 0.016, front - 0.015), (0.103, 0.025, 0.005))
            m.box(paper, (x, y - 0.015, front - 0.019), (0.087, 0.017, 0.003))
        for x in [-0.455, 0.455]:
            m.box(
                oak,
                (x, y - 0.036, (front + back) / 2),
                (0.032, 0.045, back - front - 0.018),
            )
    if not low:
        # Narrow sloping maple crown, open above the top display shelf.
        m.box(oak, (0, top - 0.032, back - 0.022), (0.995, 0.064, 0.115))
        m.quad(
            oak,
            [
                (-0.497, top - 0.026, back - 0.144),
                (-0.497, top + 0.008, back + 0.036),
                (0.497, top + 0.008, back + 0.036),
                (0.497, top - 0.026, back - 0.144),
            ],
        )
        m.box(oak, (0, top - 0.036, back - 0.139), (0.995, 0.021, 0.013))
    return m


def entry_table(folder, end):
    """Each half occupies one real table square; the mortised leg pair is at the outside end."""
    m = Model("pottery-display64-table-" + ("left" if end < 0 else "right"), folder)
    oak = m.material(
        "Oiled maple base", (0.63, 0.52, 0.41), 0.53, base="quarter-cut.jpg"
    )
    endgrain = m.material("Maple edge band", (0.47, 0.30, 0.16), 0.44)
    zinc = m.material("Galvanized apron", (0.47, 0.51, 0.45), 0.40, 0.34)
    porcelain = m.material("Warm-white tile table", (0.92, 0.88, 0.73), 0.29)
    grout = m.material("Putty grey grout", (0.48, 0.47, 0.40), 0.81)
    pad = m.material("Dark fibre leg glides", (0.077, 0.071, 0.055), 0.77)
    for z in [-0.279, 0.279]:
        m.box(oak, (end * 0.419, 0.398, z), (0.081, 0.736, 0.083))
        m.box(pad, (end * 0.419, 0.016, z), (0.087, 0.032, 0.089))
        m.box(oak, (0, 0.694, z), (0.996, 0.100, 0.052))
    m.box(oak, (end * 0.419, 0.242, 0), (0.056, 0.062, 0.560))
    m.box(oak, (0, 0.244, 0), (0.996, 0.044, 0.056))
    m.box(zinc, (0, 0.751, 0), (0.989, 0.048, 0.656))
    m.box(endgrain, (0, 0.789, 0), (0.997, 0.047, 0.677))
    m.box(grout, (0, 0.816, 0), (0.996, 0.014, 0.660))
    for x in [-0.375, -0.125, 0.125, 0.375]:
        for z in [-0.164, 0.164]:
            m.box(porcelain, (x, 0.827, z), (0.247, 0.014, 0.325))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--models", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().models
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temp:
        folder = Path(temp)
        veneers(folder)
        painted_boards(folder)
        for model in [
            case(folder, False),
            case(folder, True),
            entry_table(folder, -1),
            entry_table(folder, 1),
            *sale_models(folder),
        ]:
            model.write(output)


if __name__ == "__main__":
    main()
