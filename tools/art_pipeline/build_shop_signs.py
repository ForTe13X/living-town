"""Build the six original painted shop signs. Uses the OFL Fira Sans shipped with Bevy Feathers 0.20.1."""

import argparse
import os
import tempfile
from pathlib import Path

from build_court_props import ROOT, Model
from PIL import Image, ImageDraw, ImageFont

SIGNS = [
    ("books-0", "PAGE TURNER", "BOOKS", "#284948", "#eee0af", "#d5ad64"),
    ("books-1", "INK & ASH", "BOOKS", "#663e36", "#f3dfb5", "#c79b6f"),
    ("grocery-0", "GREEN ROW", "GROCERY", "#e8dfb6", "#153e31", "#a34a34"),
    ("grocery-1", "CLOVER HILL", "MARKET", "#285447", "#fff1c3", "#eea55e"),
    ("clothing-0", "NORTH LOOM", "CLOTHING", "#415570", "#f7e6c8", "#d59e73"),
    ("clothing-1", "MILL END", "CLOTHING", "#763c49", "#f9e3ba", "#bca2a1"),
    ("pottery-0", "WILLOW KILN", "POTTERY", "#514b3f", "#f4e9c9", "#c78e65"),
]


def emblem(draw, trade, primary, accent):
    if trade == "books":
        for direction in (-1, 1):
            draw.polygon(
                [
                    (135, 116),
                    (135 + direction * 62, 85),
                    (135 + direction * 65, 148),
                    (135, 171),
                ],
                fill=accent,
            )
            draw.polygon(
                [
                    (135, 109),
                    (135 + direction * 53, 77),
                    (135 + direction * 56, 138),
                    (135, 164),
                ],
                fill=primary,
            )
    elif trade == "pottery":
        draw.polygon(
            [
                (96, 90),
                (169, 90),
                (161, 104),
                (159, 125),
                (171, 146),
                (162, 163),
                (109, 163),
                (98, 153),
                (104, 131),
                (110, 111),
            ],
            fill=primary,
        )
        draw.ellipse((96, 83, 169, 98), fill=accent)
        draw.arc((146, 104, 189, 144), -100, 91, fill=accent, width=8)
        draw.line((113, 147, 161, 147), fill=accent, width=4)
    elif trade == "grocery":
        draw.ellipse((80, 91, 140, 160), fill=primary)
        draw.ellipse((110, 105, 174, 169), fill=accent)
        draw.polygon([(125, 102), (132, 77), (162, 70), (151, 89)], fill=primary)
    else:
        draw.arc((120, 72, 151, 103), 150, 475, fill=accent, width=7)
        draw.line(
            [
                (136, 100),
                (136, 111),
                (70, 147),
                (78, 155),
                (193, 155),
                (199, 147),
                (140, 111),
            ],
            fill=primary,
            width=8,
            joint="curve",
        )


def generate(fonts, folder):
    for slug, owner, trade, ground, ink, trim in SIGNS:
        with tempfile.TemporaryDirectory() as tmp:
            local = Path(tmp)
            im = Image.new("RGB", (1024, 232), ground)
            draw = ImageDraw.Draw(im)
            draw.rounded_rectangle((8, 8, 1015, 223), radius=12, outline=trim, width=6)
            emblem(draw, slug.split("-")[0], ink, trim)
            draw.line((226, 42, 226, 190), fill=trim, width=3)
            main = ImageFont.truetype(
                str(
                    fonts
                    / (
                        "FiraSans-BoldItalic.ttf"
                        if slug.endswith("1")
                        else "FiraSans-Bold.ttf"
                    )
                ),
                134,
            )
            small = ImageFont.truetype(str(fonts / "FiraSans-Bold.ttf"), 40)
            draw.text((254, 42), owner, font=small, fill=ink, anchor="lt")
            draw.text((246, 85), trade, font=main, fill=ink, anchor="lt")
            im.save(local / "enamel.jpg", quality=94, subsampling=0)
            model = Model("retail-sign-" + slug, local)
            metal = model.material(
                "Formed sign cabinet", (0.18, 0.20, 0.18), 0.52, 0.47
            )
            rail = model.material(
                "Oxidized mounting rail", (0.39, 0.33, 0.22), 0.62, 0.45
            )
            sign = model.material("Printed enamel", (1, 1, 1), 0.70, base="enamel.jpg")
            model.box(metal, (0, 0, 0), (4.12, 0.93, 0.13))
            model.quad(
                sign,
                [
                    (2.02, -0.448, -0.068),
                    (-2.02, -0.448, -0.068),
                    (-2.02, 0.448, -0.068),
                    (2.02, 0.448, -0.068),
                ],
            )
            for x in (-1.52, 1.52):
                model.box(rail, (x, -0.1, 0.13), (0.085, 0.57, 0.14))
            model.write(folder)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--fonts", type=Path, help="Folder containing the Fira Sans font files"
    )
    args = parser.parse_args()
    registry = (
        Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
    )
    fonts = args.fonts or next(registry.glob("*/bevy_feathers-0.20.1/src/assets/fonts"))
    generate(fonts, ROOT / "assets/kits/models")
