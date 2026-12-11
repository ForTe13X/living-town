"""Build the original residential partition kit in metres.

The wall and fixed casing mount at the midpoint of a signed edge, with Y=0
at the finished floor, X along the edge and +Z pointing into the child room.
The moving leaf mounts at X=-.392, Z=.052 relative to the casing and opens
through a negative Y quarter turn.
"""

from argparse import ArgumentParser
from math import cos, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_living128_decor import substrate


def plaster_maps(folder):
    side = 256
    rng = Random(27133)
    height = [
        6 * sin(x * .22 + 1.7 * sin(y * .033))
        + 5 * cos(y * .126 - x * .043)
        + rng.uniform(-9, 9)
        for y in range(side) for x in range(side)
    ]
    colour = Image.new("RGB", (side, side))
    colour.putdata([
        tuple(round(base + .37 * sample) for base in (205, 193, 171))
        for sample in height
    ])
    colour.save(folder / "limewash.jpg", quality=93, subsampling=0)

    def at(x, y):
        return height[(y % side) * side + x % side]

    def normal(x, y):
        nx = (at(x - 1, y) - at(x + 1, y)) * .009
        ny = (at(x, y + 1) - at(x, y - 1)) * .009
        factor = 127 / sqrt(1 + nx * nx + ny * ny)
        return round(128 + nx * factor), round(128 + ny * factor), round(128 + factor)

    bump = Image.new("RGB", (side, side))
    bump.putdata([normal(x, y) for y in range(side) for x in range(side)])
    bump.save(folder / "limewash-normal.png", optimize=True)


def wood_maps(folder):
    def grain(x, y):
        drift = 1.8 * sin(y * .025) + 1.2 * cos(y * .055 - x * .041)
        ring = sin(x * .28 + drift)
        pore = max(0, sin(x * .78 + .42 * drift) - .64)
        return 9 * ring - 17 * pore + 3 * sin(x * 1.94 + y * .058)

    vertical = substrate((256, 384), (168, 118, 71), 20511, grain)
    vertical.save(folder / "oiled-oak-vertical.jpg", quality=93, subsampling=0)
    vertical.transpose(Image.Transpose.ROTATE_90).save(
        folder / "oiled-oak-horizontal.jpg", quality=93, subsampling=0
    )
    substrate((240, 360), (142, 112, 77), 22367, grain).save(
        folder / "smoked-oak-field.jpg", quality=93, subsampling=0
    )


def timber(model, horizontal=False):
    direction = "horizontal" if horizontal else "vertical"
    return model.material(f"Oiled white oak {direction} grain", (1, 1, 1), .55,
                          base=f"oiled-oak-{direction}.jpg")


def box(model, material, left, right, bottom, top, front, back):
    center = ((left + right) / 2, (bottom + top) / 2, (front + back) / 2)
    model.box(material, center, (right - left, top - bottom, back - front))


def wall(folder):
    model = Model("partition133-wall", folder)
    plaster = model.material("Warm hand-floated lime plaster", (1, 1, 1), .91,
                             base="limewash.jpg", normal="limewash-normal.png")
    oak = timber(model, horizontal=True)
    felt = model.material("Brown-grey cutaway liner", (.159, .105, .078), .94)
    seam = model.material("Oak skirting rebate", (.307, .181, .090), .69)

    box(model, plaster, -.499, .499, .000, .353, -.047, .047)
    for side in (-1, 1):
        # A 75 mm base, a recessed upper shoulder and a rounded top bead.
        def skirting(material, y0, y1, z0, z1):
            lo, hi = sorted((z0 * side, z1 * side))
            box(model, material, -.499, .499, y0, y1, lo, hi)

        skirting(oak, .003, .068, .047, .057)
        skirting(seam, .068, .073, .047, .055)
        skirting(oak, .073, .084, .047, .052)
        skirting(oak, .344, .356, .046, .056)
    box(model, felt, -.499, .499, .353, .357, -.046, .046)
    for lo, hi in ((-.056, -.039), (.039, .056)):
        box(model, oak, -.499, .499, .356, .360, lo, hi)
    return model


def jamb_piece(model, material, side, u0, u1, y0, y1, z0, z1):
    lo, hi = sorted((side * u0, side * u1))
    box(model, material, lo, hi, y0, y1, z0, z1)


def casing(folder):
    model = Model("partition133-casing", folder)
    oak = timber(model)
    header = timber(model, horizontal=True)
    smoked = model.material("Smoked oak door stop", (.230, .132, .067), .62)
    brass = model.material("Brushed dark bronze strike plate", (.33, .235, .124), .49, .69)
    recess = model.material("Latch mortise", (.047, .036, .029), .79)

    for side in (-1, 1):
        jamb_piece(model, oak, side, .406, .493, .000, 2.145, -.061, .061)
        jamb_piece(model, smoked, side, .406, .419, .009, 2.128, -.033, -.018)
        for plane in (-1, 1):
            lo, hi = sorted((plane * .061, plane * .074))
            jamb_piece(model, oak, side, .423, .499, .000, 2.170, lo, hi)
            lo, hi = sorted((plane * .074, plane * .079))
            jamb_piece(model, oak, side, .436, .489, .000, 2.161, lo, hi)
    box(model, header, -.493, .493, 2.128, 2.176, -.061, .061)
    for plane in (-1, 1):
        lo, hi = sorted((plane * .061, plane * .074))
        box(model, header, -.499, .499, 2.150, 2.198, lo, hi)
        lo, hi = sorted((plane * .074, plane * .079))
        box(model, header, -.489, .489, 2.161, 2.200, lo, hi)

    # The bevelled sill is only twelve millimetres above the finished floor.
    box(model, header, -.407, .407, .000, .008, -.077, .077)
    box(model, header, -.406, .406, .008, .012, -.057, .057)
    box(model, brass, .403, .406, .934, 1.039, -.009, .029)
    box(model, recess, .402, .403, .967, 1.008, -.002, .018)
    return model


def leaf_frame(model, styles):
    oak, rail, field, bead = styles
    box(model, field, .023, .761, .031, 2.096, -.040, -.009)
    for x0, x1 in ((.000, .083), (.695, .782)):
        box(model, oak, x0, x1, .018, 2.108, -.046, -.004)
    for bottom, top in ((.018, .142), (.693, .817), (1.987, 2.108)):
        box(model, rail, .083, .695, bottom, top, -.046, -.004)

    for bottom, top in ((.142, .693), (.817, 1.987)):
        for z in (-.044, -.006):
            for x in (.083, .686):
                box(model, bead, x, x + .009, bottom, top, z - .002, z + .002)
            for y in (bottom, top - .009):
                box(model, bead, .092, .686, y, y + .009, z - .002, z + .002)


def leaf(folder):
    model = Model("partition133-leaf", folder)
    oak = timber(model)
    rail = timber(model, horizontal=True)
    field = model.material("Recessed smoked-oak panels", (1, 1, 1), .64,
                           base="smoked-oak-field.jpg")
    bead = model.material("Stained oak moulding", (.327, .190, .086), .57)
    brass = model.material("Quiet brushed bronze", (.37, .254, .135), .43, .73)
    fastener = model.material("Dark metal fasteners", (.163, .123, .089), .50, .64)
    leaf_frame(model, (oak, rail, field, bead))

    # Two small butt hinges share the exact runtime pivot. Their pins remain
    # within the signed jamb aperture as the leaf swings.
    for y in (.234, 1.855):
        box(model, brass, .005, .032, y - .040, y + .040, -.008, -.003)
        rod(model, brass, (0, y - .042, 0), (0, y + .042, 0), .007, .007, 10)
        rod(model, fastener, (0, y + .040, 0), (0, y + .045, 0), .008, .008, 10)

    for side, surface in ((-1, -.046), (1, -.004)):
        spindle = (.731, 1.002, surface)
        plate = (.731, 1.002, surface + side * .006)
        grip = (.731, 1.002, surface + side * .043)
        rod(model, brass, spindle, plate, .025, .022, 12)
        rod(model, brass, plate, grip, .010, .009, 10)
        rod(model, brass, grip, (.655, .996, grip[2]), .013, .009, 10)
        rod(model, brass, (.731, .949, surface), (.731, .949, plate[2]), .012, .012, 10)
    box(model, brass, .782, .786, .947, 1.028, -.034, -.016)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="partition133-textures-") as temporary:
        folder = Path(temporary)
        plaster_maps(folder)
        wood_maps(folder)
        for build in (wall, casing, leaf):
            build(folder).write(output)


if __name__ == "__main__":
    main()
