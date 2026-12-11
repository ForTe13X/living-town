"""Create inset enamel signs for the existing teller and forms case fronts."""

from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT


def sign(name, background, source, output):
    swatch = Image.new("RGB", (256, 64), background)
    draw = ImageDraw.Draw(swatch)
    draw.rectangle((3, 3, 252, 60), outline=(167, 137, 92), width=2)
    draw.text((128, 31), name.upper(), fill=(238, 226, 191),
              font=ImageFont.load_default(size=33), anchor="mm")
    swatch.save(source / "enamel.png")

    model = Model(f"bank149-{name}-plaque", source)
    edge = model.material("Satin bronze backing", (0.45, 0.33, 0.19), 0.41, 0.54)
    face = model.material("Printed enamel face", (1., 1., 1.), 0.53, base="enamel.png")
    # Negative Z faces the visitor. The plate meets the original case rail at z=-.351.
    model.box(edge, (0., 0.819, -0.356), (0.454, 0.111, 0.014))
    model.quad(face, [(0.220, 0.766, -0.364), (-0.220, 0.766, -0.364),
                      (-0.220, 0.872, -0.364), (0.220, 0.872, -0.364)])
    model.write(output)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as scratch:
        source = Path(scratch)
        sign("forms", (58, 70, 62), source, output)
        sign("teller", (77, 50, 40), source, output)


if __name__ == "__main__":
    main()
