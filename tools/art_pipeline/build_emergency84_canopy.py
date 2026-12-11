"""Build one four-metre canopy panel, one post and the original arrival fascia."""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT


def textures(folder):
    random = Random(84101)
    for name, size, color in [
        ("roof", (320, 260), (146, 156, 151)),
        ("steel", (224, 432), (65, 90, 95)),
        ("fascia", (768, 128), (153, 55, 45)),
    ]:
        img = Image.new("RGB", size)
        pixels = img.load()
        for y in range(size[1]):
            for x in range(size[0]):
                value = sin(y / 17 + sin(x / 26)) * 4 + random.randrange(-4, 5)
                if y > size[1] * 0.91:
                    value -= 4
                pixels[x, y] = tuple(round(component + value) for component in color)
        draw = ImageDraw.Draw(img)
        if name == "fascia":
            cream = (253, 241, 211)
            draw.rounded_rectangle((8, 8, 759, 119), radius=10, outline=cream, width=3)
            draw.line((101, 15, 101, 112), fill=cream, width=3)
            draw.rounded_rectangle((44, 30, 63, 96), radius=3, fill=cream)
            draw.rounded_rectangle((20, 53, 87, 72), radius=3, fill=cream)
            draw.text((431, 47), "EMERGENCY", anchor="mm",
                      font=ImageFont.load_default(size=67), stroke_width=1, fill=cream)
            draw.text((431, 98), "AMBULANCE TRANSFER", anchor="mm",
                      font=ImageFont.load_default(size=26), fill=cream)
        img.save(folder / f"{name}.jpg", quality=94, subsampling=0)


def roof(folder):
    m = Model("emergency84-canopy", folder)
    sheet = m.material("Weathered zinc roof skin", (1., 1., 1.), .67, .32, base="roof.jpg")
    steel = m.material("Seamed blue-green painted steel", (1., 1., 1.), .65, .25, base="steel.jpg")
    ceiling = m.material("Canopy soffit", (.49, .52, .47), .77)
    dark = m.material("Rain gutter", (.15, .19, .19), .59, .35)
    light = m.material("Frosted housings", (.72, .75, .67), .40)
    m.box(ceiling, (0, 3.222, 0), (4., .064, 3.0))
    m.box(steel, (0, 3.395, -1.492), (4., .365, .14))
    m.box(steel, (0, 3.33, 1.489), (4., .234, .14))
    m.box(dark, (0, 3.446, 1.555), (4., .109, .112))
    m.quad(sheet, [(-2, 3.591, -1.565), (-2, 3.446, 1.554),
                   (2, 3.446, 1.554), (2, 3.591, -1.565)])
    for i in range(10):
        x = -1.8 + i * .4
        m.quad(steel, [(x-.022, 3.608, -1.565), (x-.022, 3.463, 1.554),
                       (x+.022, 3.463, 1.554), (x+.022, 3.608, -1.565)])
    for x in [-1.3, 1.3]:
        m.box(steel, (x, 3.174, 0), (.53, .058, .22))
        m.box(light, (x, 3.137, 0), (.457, .018, .166))
    return m


def bracket(folder):
    m = Model("emergency84-support", folder)
    steel = m.material("Painted structural post", (1, 1, 1), .65, .25, base="steel.jpg")
    foot = m.material("Bolted foundation shoe", (.26, .29, .28), .74, .35)
    cream = m.material("Faded reflective inset", (.80, .68, .37), .62)
    m.box(foot, (0, .044, 0), (.34, .088, .34))
    m.box(steel, (0, 1.65, 0), (.161, 3.249, .18))
    m.box(cream, (0, .854, 0), (.166, .075, .184))
    m.box(steel, (0, 3.237, -.23), (.239, .080, .62))
    for x in [-.113, .113]:
        for z in [-.113, .113]:
            m.box(foot, (x, .096, z), (.046, .026, .046))
    return m


def fascia(folder):
    m = Model("emergency84-fascia", folder)
    red = m.material("Original emergency sign enamel", (1, 1, 1), .57, base="fascia.jpg")
    # Restrict the high contrast text to the actual display face.
    shell = m.material("Backing", (.29, .28, .235), .61, .37)
    m.box(shell, (0, 3.467, 0), (3.49, .543, .049))
    m.quad(red, [(1.725, 3.204, -.026), (-1.725, 3.204, -.026),
                 (-1.725, 3.730, -.026), (1.725, 3.730, -.026)])
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="emergency84-") as temporary:
        folder = Path(temporary)
        textures(folder)
        for build in (roof, bracket, fascia):
            build(folder).write(args.output)


if __name__ == "__main__":
    main()
