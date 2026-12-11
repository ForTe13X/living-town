"""Bake cinema block parquet, aisle carpeting and framed program boards."""

from argparse import ArgumentParser
from math import pi
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageOps

from build_court_props import Model, ROOT
from build_ground_soils import SIZE, noise, write_ktx2
from build_library138_surfaces import mips


PARQUET_PERIOD = 1.80
CARPET_PERIOD = 0.64


def parquet():
    rng = np.random.default_rng(150078)
    axis = (np.arange(SIZE, dtype=np.float32) + 0.5) * (12 / SIZE)
    index = axis.astype(int)
    u, v = np.meshgrid(axis % 1., axis % 1.)
    grain_u = np.where((index[:, None] + index) % 2 == 0, u, v)
    grain_v = np.where((index[:, None] + index) % 2 == 0, v, u)
    block = rng.uniform(-1., 1., size=(12, 12, 3))[index[:, None], index]
    dye, phase, figure = np.moveaxis(block, 2, 0)
    curl = 0.13 * np.sin(2 * pi * grain_u + phase * 2.2)
    tracks = 8.8 * grain_v + curl + figure * 0.41
    grain = np.sin(2 * pi * tracks) + 0.27 * np.sin(2 * pi * tracks * 2.6)
    pores = np.sin(2 * pi * (26.1 * grain_v + 0.26 * grain + phase * 3.4))
    wear = noise(rng, 24) - 0.5
    fibres = noise(rng, 199) - 0.5
    edge = np.minimum.reduce([u, 1 - u, v, 1 - v])
    joint = np.clip(edge * 52, 0., 1.)
    shade = 9 * dye + 5.5 * grain + 2.2 * pores + 3.2 * wear + 2.6 * fibres
    colour = np.array([180., 142., 109.]) + shade[..., None] * np.array([1., .94, .76])
    colour -= (1. - joint)[..., None] * [43., 40., 31.]
    height = 0.00091 * joint + 0.00010 * grain + 0.000047 * pores + 0.00004 * fibres
    roughness = 0.47 + 0.06 * wear + 0.017 * grain + 0.12 * (1. - joint)
    return height, colour, roughness


def carpet():
    rng = np.random.default_rng(150528)
    axis = (np.arange(SIZE, dtype=np.float32) + 0.5) / SIZE
    fleck = noise(rng, 191) - 0.5
    shifts = noise(rng, 29) - 0.5
    wool = np.sin(2 * pi * (91 * axis + 0.26 * shifts))
    loop = np.cos(2 * pi * (171 * axis[:, None] + 0.38 * wool))
    rows = np.cos(2 * pi * (9 * axis[:, None] + 4 * axis + 0.12 * shifts))
    weave = 0.60 * wool + 0.40 * loop
    dye = 13.0 * shifts + 9.0 * fleck + 6.0 * weave + 4.6 * rows
    colour = np.array([179., 163., 151.]) + dye[..., None]
    height = 0.00061 * wool + 0.00040 * loop + 0.00025 * fleck
    roughness = 0.88 + 0.025 * weave + 0.024 * shifts
    return height, colour, roughness


def still(name, frame):
    with Image.open(ROOT / 'assets/kits/models' / name) as reel:
        w, h = reel.width // 16, reel.height // 8
        x, y = (frame % 16) * w, (frame // 16) * h
        return ImageOps.fit(reel.crop((x, y, x + w, y + h)), (232, 68), Image.Resampling.LANCZOS)


def program_board(number, source, output):
    cream, brass = (233, 219, 177), (185, 147, 94)
    paper = Image.new('RGB', (320, 416), (39, 51, 48) if number == 1 else (65, 47, 49))
    draw = ImageDraw.Draw(paper)
    draw.rectangle((9, 9, 310, 406), outline=brass, width=3)
    def line(y, value, size):
        draw.text((160, y), value, fill=cream, anchor='mm', font=ImageFont.load_default(size=size))
    line(32, 'PICTURE HOUSE', 22)
    line(91, f'SCREEN {number}', 48)
    draw.line((44, 127, 276, 127), fill=brass, width=2)
    for i, (name, title, frame) in enumerate((('wetland-reel.jpg', 'WETLAND WALK', 21),
                                              ('observatory-reel.jpg', 'OBSERVATORY', 45))):
        y = 149 + i * 116
        paper.paste(still(name, frame), (44, y))
        draw.rectangle((44, y, 275, y + 67), outline=brass, width=2)
        line(y + 88, title, 20)
    paper.save(source / 'programme.png')

    board = Model(f'cinema150-screen-{number}', source)
    metal = board.material('Brushed frame', (0.41, 0.30, 0.17), 0.36, 0.61)
    print_face = board.material('Glazed program print', (1., 1., 1.), 0.63, base='programme.png')
    board.box(metal, (0., 0., 0.019), (0.75, 0.92, 0.045))
    # Surface battens reach the retained base of the foyer wall in cutaway.
    for x in (-0.263, 0.263):
        board.box(metal, (x, -0.936, 0.016), (0.042, 1.010, 0.038))
        board.box(metal, (x, -1.423, 0.018), (0.105, 0.092, 0.043))
    board.quad(print_face, [(-0.348, -0.431, 0.050), (0.348, -0.431, 0.050),
                            (0.348, 0.431, 0.050), (-0.348, 0.431, 0.050)])
    board.write(output)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--surface-output', type=Path, default=ROOT / 'assets/kits/surfaces')
    parser.add_argument('--model-output', type=Path, default=ROOT / 'assets/kits/models')
    args = parser.parse_args()
    args.surface_output.mkdir(parents=True, exist_ok=True)
    args.model_output.mkdir(parents=True, exist_ok=True)
    for name, period, render in (('block-parquet', PARQUET_PERIOD, parquet),
                                 ('aisle-carpet', CARPET_PERIOD, carpet)):
        for channel, levels in mips(*render(), period).items():
            dst = args.surface_output / f'cinema150-{name}-{channel}.ktx2'
            write_ktx2(dst, levels, channel == 'Diffuse', writer=b'Survival Lab cinema foyer')
            print(f'{dst.name}  {len(levels)} mips  {dst.stat().st_size:,} bytes')
    with TemporaryDirectory() as scratch:
        for number in (1, 2):
            program_board(number, Path(scratch), args.model_output)


if __name__ == '__main__':
    main()
