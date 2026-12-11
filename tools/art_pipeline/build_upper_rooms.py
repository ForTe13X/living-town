"""Generate v66 hardwood wall shelves, their two removable display families, and sitting-room furniture."""

from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_bank_fittings import veneers
from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from upper_room_prints import papers

LOW, HIGH = 1.065, 1.75
WALL, FRONT = 0.453, 0.118


def shelf(folder):
    m = Model("upper-hardwood-shelf", folder)
    grain = m.material(
        "Shellacked quarter-sawn hardwood",
        (0.68, 0.45, 0.31),
        0.44,
        base="quarter-cut.jpg",
    )
    lip = m.material("Rubbed and burnished nosing", (0.45, 0.24, 0.13), 0.37)
    screw = m.material("Slotted bronze screws", (0.41, 0.31, 0.18), 0.31, 0.74)
    screwcut = m.material("Dark screw slots", (0.085, 0.066, 0.044), 0.74)
    for y in (LOW, HIGH):
        m.box(grain, (0, y - 0.025, (WALL + FRONT) / 2), (0.998, 0.050, WALL - FRONT))
        m.box(lip, (0, y - 0.025, FRONT - 0.002), (0.994, 0.030, 0.012))
        m.box(grain, (0, y + 0.011, WALL - 0.008), (0.993, 0.027, 0.018))
        for x in (-0.345, 0.345):
            # The recessed cleat meets both edge walls and plaster on tile-centred walls.
            m.box(grain, (x, y - 0.155, 0.458), (0.045, 0.231, 0.102))
            m.box(grain, (x, y - 0.067, 0.316), (0.045, 0.035, 0.251))
            rod(
                m,
                grain,
                (x, y - 0.243, WALL - 0.037),
                (x, y - 0.066, 0.225),
                0.018,
                0.022,
                8,
            )
            for h in (y - 0.115, y - 0.242):
                m.box(screw, (x, h, WALL - 0.044), (0.022, 0.022, 0.006))
                m.box(screwcut, (x, h, WALL - 0.048), (0.014, 0.003, 0.001))
    return m


def image_front(m, mat, x, y, z, w, h):
    m.quad(
        mat,
        [
            (x + w / 2, y - h / 2, z),
            (x - w / 2, y - h / 2, z),
            (x - w / 2, y + h / 2, z),
            (x + w / 2, y + h / 2, z),
        ],
    )


def image_top(m, mat, x, y, z, w, d):
    m.quad(
        mat,
        [
            (x - w / 2, y, z + d / 2),
            (x + w / 2, y, z + d / 2),
            (x + w / 2, y, z - d / 2),
            (x - w / 2, y, z - d / 2),
        ],
    )


def frame(m, mats, x, y, z, w, h, art, colour):
    edge, liner, image = colour, mats["mat"], mats[art]
    depth = 0.023
    m.box(edge, (x, y, z), (w, h, depth))
    m.box(liner, (x, y, z - depth * 0.54), (w - 0.020, h - 0.020, 0.004))
    image_front(m, image, x, y, z - depth * 0.54 - 0.0024, w - 0.045, h - 0.044)
    for end in (-1, 1):
        m.box(edge, (x + end * (w / 2 - 0.005), y, z - 0.014), (0.010, h, 0.008))
        m.box(
            edge, (x, y + end * (h / 2 - 0.005), z - 0.014), (w - 0.014, 0.010, 0.008)
        )


def palette(m):
    data = {
        "ink": ("Black case", (0.074, 0.084, 0.082), 0.56),
        "mat": ("Cotton mat", (0.84, 0.79, 0.66), 0.93),
        "paper": ("Trimmed cream pages", (0.86, 0.79, 0.63), 0.95),
        "foil": ("Faded gilding", (0.71, 0.54, 0.29), 0.48),
        "wood": ("Molded walnut", (0.35, 0.18, 0.10), 0.51),
        "silver": ("Silvered edge", (0.56, 0.56, 0.51), 0.30),
    }
    out = {k: m.material(*args) for k, args in data.items()}
    for k, tex in [
        ("portrait", "portrait.jpg"),
        ("estuary", "estuary.jpg"),
        ("farm", "autumn-road.jpg"),
        ("news", "weekly.jpg"),
        ("guide", "record.jpg"),
        ("vhs", "tape.jpg"),
    ]:
        out[k] = m.material(k + " original print", (1, 1, 1), 0.82, base=tex)
    out["cloth"] = [
        m.material("Bound volume " + str(i), c, 0.79)
        for i, c in enumerate(
            [
                (0.35, 0.12, 0.10),
                (0.20, 0.32, 0.33),
                (0.51, 0.41, 0.19),
                (0.22, 0.21, 0.33),
                (0.37, 0.43, 0.26),
                (0.55, 0.31, 0.20),
            ]
        )
    ]
    return out


def book(m, a, x, y, z, w, h, depth, colour):
    jacket = a["cloth"][colour % len(a["cloth"])]
    m.box(a["paper"], (x, y + h / 2, z), (w - 0.009, h - 0.007, depth - 0.011))
    for side in (-1, 1):
        m.box(jacket, (x + side * (w - 0.005) / 2, y + h / 2, z), (0.005, h, depth))
    front = z - depth / 2
    m.box(jacket, (x, y + h / 2, front), (w, h, 0.011))
    for t in (0.13, 0.70, 0.85):
        m.box(a["foil"], (x, y + t * h, front - 0.006), (w * 0.73, 0.004, 0.002))
    if colour % 2 == 0:
        m.box(a["mat"], (x, y + 0.53 * h, front - 0.006), (w * 0.61, 0.033, 0.002))


def horizontal(m, a, x, y, z, w, d, thick, jacket, ink):
    jacket = a[jacket] if isinstance(jacket, str) else a["cloth"][jacket]
    m.box(a["paper"], (x, y + thick / 2, z), (w - 0.008, thick - 0.005, d - 0.006))
    for ty in (0.002, thick - 0.002):
        m.box(jacket, (x, y + ty, z), (w, 0.004, d))
    image_top(m, a[ink], x, y + thick + 0.0004, z, w - 0.010, d - 0.010)


def cassette(m, a, x, y, z, standing):
    if standing:
        m.box(a["ink"], (x, y + 0.113, z), (0.052, 0.226, 0.151))
        m.box(a["mat"], (x, y + 0.125, z - 0.078), (0.041, 0.158, 0.004))
        m.box(a["cloth"][3], (x, y + 0.157, z - 0.081), (0.033, 0.043, 0.002))
    else:
        m.box(a["ink"], (x, y + 0.022, z), (0.215, 0.044, 0.145))
        image_top(m, a["vhs"], x, y + 0.0444, z, 0.197, 0.134)
        m.box(a["mat"], (x, y + 0.024, z - 0.074), (0.129, 0.019, 0.003))


def book_row(m, a, left, y, volumes):
    """Lay adjacent spines along a board, seating the foot of every volume on the wood."""
    for width, height, depth, colour in volumes:
        book(m, a, left + width / 2, y, 0.158 + depth / 2, width, height, depth, colour)
        left += width + 0.004


def still_life(folder, family, full):
    m = Model("upper-shelf-" + family + ("-full" if full else "-few"), folder)
    a = palette(m)
    if family == "library":
        low = [(0.076, 0.300, 0.218, 0), (0.082, 0.359, 0.228, 3)]
        upper = [(0.080, 0.334, 0.234, 1)]
        if full:
            low.extend(
                [
                    (0.056, 0.288, 0.207, 4),
                    (0.071, 0.362, 0.221, 2),
                    (0.067, 0.326, 0.205, 1),
                ]
            )
            upper.extend(
                [
                    (0.062, 0.305, 0.214, 4),
                    (0.056, 0.353, 0.233, 2),
                    (0.074, 0.328, 0.215, 5),
                    (0.055, 0.360, 0.228, 0),
                    (0.053, 0.282, 0.205, 3),
                ]
            )
        book_row(m, a, -0.460, LOW, low)
        cassette(m, a, -0.424, HIGH, 0.253, True)
        book_row(m, a, -0.372, HIGH, upper)
        frame(m, a, 0.039, LOW + 0.122, 0.297, 0.205, 0.244, "portrait", a["wood"])
        horizontal(m, a, 0.320, LOW, 0.249, 0.294, 0.226, 0.036, 1, "guide")
        horizontal(m, a, 0.248, HIGH, 0.261, 0.355, 0.241, 0.039, 5, "news")
        if full:
            horizontal(m, a, 0.322, LOW + 0.036, 0.261, 0.266, 0.211, 0.045, 2, "guide")
            cassette(m, a, 0.267, HIGH + 0.039, 0.245, False)
    else:
        horizontal(m, a, -0.308, LOW, 0.258, 0.310, 0.227, 0.024, "mat", "news")
        cassette(m, a, 0.311, LOW, 0.233, False)
        books = [
            (0.071, 0.367, 0.236, 4),
            (0.062, 0.318, 0.225, 5),
            (0.060, 0.307, 0.221, 0),
        ]
        if full:
            books.extend([(0.066, 0.341, 0.229, 2), (0.073, 0.365, 0.238, 1)])
        book_row(m, a, -0.443, HIGH, books)
        horizontal(m, a, 0.284, HIGH, 0.254, 0.342, 0.236, 0.034, 0, "guide")
        if full:
            book_row(
                m,
                a,
                -0.146,
                LOW,
                [
                    (0.060, 0.318, 0.209, 1),
                    (0.074, 0.349, 0.229, 5),
                    (0.054, 0.293, 0.214, 3),
                    (0.068, 0.369, 0.238, 0),
                ],
            )
            horizontal(
                m, a, -0.306, LOW + 0.024, 0.254, 0.293, 0.220, 0.025, "mat", "news"
            )
            cassette(m, a, 0.317, LOW + 0.044, 0.244, False)
            frame(
                m, a, 0.008, HIGH + 0.109, 0.277, 0.179, 0.218, "portrait", a["silver"]
            )
            horizontal(
                m, a, 0.278, HIGH + 0.034, 0.248, 0.307, 0.217, 0.046, 4, "guide"
            )
    return m


def pictures(folder, reverse):
    m = Model("upper-family-gallery-" + ("estuary" if reverse else "farm"), folder)
    a = palette(m)
    dark = m.material(
        "Old walnut moulding", (0.34, 0.20, 0.12), 0.39, base="quarter-cut.jpg"
    )
    pale = m.material("Painted ivory moulding", (0.79, 0.73, 0.58), 0.63)
    # One real wall bay contains a main painting and two small family prints in different frames.
    frame(
        m, a, -0.180, 1.702, 0.412, 0.510, 0.444, "estuary" if reverse else "farm", dark
    )
    frame(
        m, a, 0.240, 1.817, 0.414, 0.220, 0.187, "farm" if reverse else "estuary", pale
    )
    frame(m, a, 0.237, 1.570, 0.414, 0.190, 0.212, "portrait", dark)
    return m


def coffee(folder):
    m = Model("upper-oval-glass-table", folder)
    wood = m.material(
        "Bent cherry apron", (0.66, 0.38, 0.26), 0.37, base="quarter-cut.jpg"
    )
    brass = m.material("Foot ferrules", (0.46, 0.32, 0.14), 0.34, 0.52)
    glass = m.material("Smoke-green glass", (0.71, 0.83, 0.79), 0.16)
    m.materials[glass]["pbrMetallicRoughness"]["baseColorFactor"][3] = 0.30
    m.materials[glass].update(alphaMode="BLEND", doubleSided=True)
    for x in (-0.291, 0.291):
        for z in (-0.165, 0.165):
            circle_part(
                m,
                wood,
                (x, 0, z),
                [
                    (0.009, 0.023, 0.024),
                    (0.095, 0.026, 0.031),
                    (0.297, 0.031, 0.036),
                    (0.350, 0.044, 0.048),
                    (0.394, 0.032, 0.036),
                ],
                12,
            )
            circle_part(
                m, brass, (x, 0, z), [(0, 0.024, 0.025), (0.019, 0.025, 0.026)], 12
            )

    def loop(r_x, r_z, h):
        return [
            (r_x * cos(k * 2 * pi / 48), h, r_z * sin(k * 2 * pi / 48))
            for k in range(48)
        ]

    side0, side1, inside = (
        loop(0.467, 0.287, 0.354),
        loop(0.467, 0.287, 0.402),
        loop(0.420, 0.247, 0.402),
    )
    upper, lower = loop(0.423, 0.250, 0.406), loop(0.423, 0.250, 0.396)
    for i in range(48):
        j = (i + 1) % 48
        m.quad(wood, [side0[i], side1[i], side1[j], side0[j]])
        m.quad(wood, [side1[i], inside[i], inside[j], side1[j]])
        m.quad(glass, [lower[i], upper[i], upper[j], lower[j]])
        if i % 2 == 0:
            m.quad(glass, [(0, 0.406, 0), upper[(i + 2) % 48], upper[j], upper[i]])
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temp:
        folder = Path(temp)
        veneers(folder)
        papers(folder)
        shelf(folder).write(out)
        for family in ("library", "newsroom"):
            for dense in (False, True):
                still_life(folder, family, dense).write(out)
        for mode in (False, True):
            pictures(folder, mode).write(out)
        coffee(folder).write(out)


if __name__ == "__main__":
    main()
