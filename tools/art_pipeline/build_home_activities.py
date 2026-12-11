"""Build original household activity models in metres. Rebuild with Python and Pillow."""

from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_bank_fittings import veneers
from build_gallery_fittings import rod
from build_parlor_seating import rounded, circle_part
from build_upper_rooms import image_top, frame, palette
from upper_room_prints import papers
from activity_instrument import piano, bookcase, shelf_ornament, key
from activity_study import desk, file, computer, screen, lamp, pinboard
from activity_prints import textures
from activity_pantry import cupboard


def turn(m, wood, x, z, height, width):
    rings = [
        (a * height, b * width, b * width)
        for a, b in (
            (0.02, 0.48),
            (0.06, 0.54),
            (0.12, 0.4),
            (0.48, 0.56),
            (0.61, 0.78),
            (0.67, 0.64),
            (0.73, 0.72),
            (0.77, 0.86),
            (0.88, 0.65),
            (1, 0.8),
        )
    ]
    circle_part(m, wood, (x, 0, z), rings, 12)


def dining_table(folder):
    m = Model("home-activity-round-table", folder)
    top = m.material(
        "Oiled maple leaf", (0.78, 0.68, 0.51), 0.41, base="quarter-cut.jpg"
    )
    edge = m.material("Bent walnut apron", (0.41, 0.246, 0.142), 0.42)
    inlay = m.material("Boxwood stringing", (0.71, 0.51, 0.30), 0.40)
    # One turned pedestal exposes the seated knees. Four swept feet keep the full tabletop legible.
    for i in range(4):
        a = pi / 4 + pi * i / 2
        at = lambda r, y: (r * cos(a), y, r * sin(a))
        rod(m, edge, at(0.065, 0.213), at(0.18, 0.122), 0.052, 0.04)
        rod(m, edge, at(0.18, 0.122), at(0.32, 0.069), 0.04, 0.048)
        circle_part(
            m,
            edge,
            at(0.32, 0),
            [(0.006, 0.045, 0.046), (0.055, 0.052, 0.054), (0.085, 0.046, 0.048)],
            12,
        )
    circle_part(
        m,
        edge,
        (0, 0, 0),
        [
            (0.101, 0.114, 0.114),
            (0.154, 0.128, 0.128),
            (0.201, 0.091, 0.091),
            (0.273, 0.075, 0.075),
            (0.386, 0.105, 0.105),
            (0.443, 0.089, 0.089),
            (0.482, 0.066, 0.066),
            (0.539, 0.081, 0.081),
            (0.621, 0.073, 0.073),
            (0.661, 0.135, 0.135),
        ],
        24,
    )
    circle_part(
        m,
        edge,
        (0, 0, 0),
        [
            (0.654, 0.404, 0.404),
            (0.669, 0.445, 0.445),
            (0.709, 0.461, 0.461),
            (0.722, 0.486, 0.486),
        ],
        48,
    )
    circle_part(m, inlay, (0, 0, 0), [(0.713, 0.477, 0.477), (0.720, 0.483, 0.483)], 48)
    # A continuous planar UV field keeps the grain traversing the disk.
    N = 48
    h = 0.750
    r = 0.487
    ring = [(r * cos(2 * pi * i / N), h, r * sin(2 * pi * i / N)) for i in range(N)]
    for i in range(N):
        a = ring[i]
        b = ring[(i + 1) % N]
        m.quad(edge, [(a[0], 0.718, a[2]), a, b, (b[0], 0.718, b[2])])
    for i in range(0, N, 2):
        pts = [(0, h, 0), ring[(i + 2) % N], ring[(i + 1) % N], ring[i]]
        m.faces[top].append(
            [
                (
                    v,
                    (0, 1, 0),
                    (1, 0, 0, -1),
                    (v[0] / (2 * r) + 0.5, v[2] / (2 * r) + 0.5),
                )
                for v in pts
            ]
        )
    return m


def trestle_table(folder):
    m = Model("home-activity-trestle-table", folder)
    oak = m.material(
        "Oiled dark oak leaves", (0.57, 0.405, 0.27), 0.47, base="quarter-cut.jpg"
    )
    ends = m.material(
        "Breadboard ends", (0.42, 0.278, 0.172), 0.45, base="quarter-cut.jpg"
    )
    rail = m.material("Pegged oak trestle", (0.36, 0.226, 0.142), 0.51)
    peg = m.material("Ebony drawbore plugs", (0.11, 0.085, 0.058), 0.56)
    m.box(rail, (0, 0.701, 0), (1.812, 0.054, 0.837))
    # The four long leaves have uninterrupted grain between the cross-grain breadboard ends.
    for i in range(4):
        m.box(oak, (0, 0.733, (i - 1.5) * 0.224), (1.637, 0.034, 0.223))
    for sign in (-1, 1):
        m.box(ends, (0.881 * sign, 0.733, 0), (0.124, 0.034, 0.895))
        for z in (-0.302, 0.302):
            circle_part(
                m,
                peg,
                (0.862 * sign, 0.750, z),
                [(0, 0.009, 0.009), (0.001, 0.009, 0.009)],
                10,
            )
        x = 0.639 * sign
        m.box(rail, (x, 0.068, 0), (0.118, 0.104, 0.648))
        for z in (-0.235, 0.235):
            rod(m, oak, (x, 0.101, z), (x, 0.220, z * 0.46), 0.053, 0.061, 12)
        m.box(oak, (x, 0.360, 0), (0.117, 0.385, 0.150))
        for z in (-0.239, 0.239):
            rod(m, rail, (x, 0.462, 0), (x, 0.654, z), 0.048, 0.057, 12)
        m.box(rail, (x, 0.650, 0), (0.138, 0.095, 0.706))
    m.box(rail, (0, 0.227, 0), (1.472, 0.094, 0.075))
    for x in (-0.712, 0.712):
        m.box(peg, (x, 0.23, -0.005), (0.036, 0.146, 0.026))
    return m


def dining_chair(folder):
    m = Model("home-activity-dining-chair", folder)
    oak = m.material(
        "Walnut chair rails", (0.55, 0.37, 0.24), 0.49, base="quarter-cut.jpg"
    )
    cloth = m.material("Oatmeal linen", (0.78, 0.70, 0.53), 0.86)
    welt = m.material("Tobacco piping", (0.42, 0.33, 0.23), 0.79)
    for x in (-0.209, 0.209):
        turn(m, oak, x, -0.187, 0.439, 0.043)
        rod(m, oak, (x, 0.015, 0.209), (x, 0.426, 0.180), 0.020, 0.032)
        rod(m, oak, (x, 0.418, 0.183), (x, 0.949, 0.243), 0.028, 0.021)
        rod(m, oak, (x, 0.220, -0.170), (x, 0.222, 0.185), 0.016, 0.018)
    for z in (-0.174, 0.178):
        m.box(oak, (0, 0.380, z), (0.43, 0.073, 0.047))
    rounded(m, welt, (0, 0.442, -0.012), (0.49, 0.098, 0.460), 0.040)
    rounded(m, cloth, (0, 0.465, -0.021), (0.488, 0.090, 0.456), 0.043)
    rounded(m, oak, (0, 0.770, 0.232), (0.49, 0.334, 0.082), 0.053, -0.109)
    rounded(m, cloth, (0, 0.763, 0.205), (0.441, 0.292, 0.067), 0.055, -0.109)
    for x in (-0.148, 0, 0.148):
        for y in (0.681, 0.810):
            m.box(welt, (x, y, 0.168 + (y - 0.76) * 0.11), (0.012, 0.012, 0.007))
    return m


def setting(folder):
    m = Model("home-activity-place-setting", folder)
    glaze = m.material("Bone-white stoneware", (0.89, 0.88, 0.74), 0.27)
    cobalt = m.material("Blue hand-lined rim", (0.20, 0.36, 0.46), 0.36)
    cotton = m.material("Folded sage napkin", (0.40, 0.49, 0.39), 0.85)
    steel = m.material("Nickel flatware", (0.67, 0.67, 0.59), 0.28, 0.62)
    # The edge of the plate nearest the diner faces -Z, leaving the table centre clear.
    circle_part(
        m,
        glaze,
        (0, 0, 0),
        [
            (0, 0.072, 0.072),
            (0.002, 0.095, 0.095),
            (0.014, 0.104, 0.104),
            (0.018, 0.103, 0.103),
        ],
        28,
    )
    circle_part(
        m, cobalt, (0, 0.018, 0), [(0, 0.099, 0.099), (0.002, 0.098, 0.098)], 28
    )
    circle_part(m, glaze, (0, 0.020, 0), [(0, 0.091, 0.091), (0.001, 0.091, 0.091)], 28)
    m.box(cotton, (-0.139, 0.006, 0.005), (0.044, 0.011, 0.133))
    m.box(steel, (0.139, 0.007, 0.003), (0.010, 0.009, 0.150))
    for i in (-1, 0, 1):
        m.box(steel, (0.139 + 0.006 * i, 0.009, -0.073), (0.003, 0.005, 0.028))
    return m


def rug(folder, name):
    m = Model("home-activity-rug-" + name, folder)
    mat = m.material(
        "Bound wool with a woven floral repeat",
        (1, 0.97, 0.90),
        0.96,
        base=name + ".jpg",
    )
    image_top(m, mat, 0, 0.002, 0, 1, 1)
    return m


def music_art(folder, edition):
    m = Model("home-activity-piano-print-" + str(edition), folder)
    a = palette(m)
    a["field"] = m.material(
        "Deep figured frame", (0.43, 0.25, 0.15), 0.45, base="quarter-cut.jpg"
    )
    if edition == 0:
        frame(m, a, 0, 1.686, 0.422, 0.572, 0.376, "estuary", a["field"])
    else:
        frame(m, a, -0.158, 1.713, 0.424, 0.286, 0.302, "portrait", a["wood"])
        frame(m, a, 0.157, 1.684, 0.423, 0.301, 0.234, "farm", a["field"])
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        veneers(folder)
        papers(folder)
        textures(folder)
        for model in (
            piano(folder),
            key(folder),
            bookcase(folder),
            shelf_ornament(folder, 0),
            shelf_ornament(folder, 1),
            desk(folder, True),
            desk(folder, False),
            file(folder),
            computer(folder),
            screen(folder),
            lamp(folder),
            pinboard(folder, 0),
            pinboard(folder, 1),
            cupboard(folder),
            dining_table(folder),
            trestle_table(folder),
            dining_chair(folder),
            setting(folder),
            rug(folder, "madder-kilim"),
            rug(folder, "sage-kilim"),
            rug(folder, "tobacco-medallion"),
            rug(folder, "moss-medallion"),
            music_art(folder, 0),
            music_art(folder, 1),
        ):
            model.write(output)


if __name__ == "__main__":
    main()
