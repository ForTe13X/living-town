"""Build the v64 stock register, miniature maple, table ceramics, shelves and wall prints."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_focal_furniture import shell
from build_gallery_fittings import rod, bookcase
from build_parlor_seating import circle_part, rounded
from build_service_court import docket
from guest_linen import textiles
from court_paper import records
from workroom_art import print_panel, stock_screen


def stock_register(folder, screen):
    m = Model("workroom-monitor" if screen else "workroom-keyboard", folder)
    ivory = m.material("Parchment-coloured moulded case", (0.79, 0.75, 0.63), 0.48)
    blue = m.material("Blue graphite injection moulding", (0.19, 0.25, 0.28), 0.48)
    dark = m.material("Charcoal vent and key bed", (0.070, 0.099, 0.108), 0.64)
    brass = m.material("Brushed brass model plate", (0.62, 0.43, 0.20), 0.38, 0.55)
    key = m.material("Sand-coloured keycaps", (0.87, 0.83, 0.71), 0.51)
    teal = m.material("Teal function keys", (0.21, 0.45, 0.46), 0.50)
    amber = m.material("Ochre return key", (0.76, 0.43, 0.17), 0.49)
    if screen:
        shell(
            m,
            ivory,
            0,
            0.163,
            [
                (-0.129, 0.419, 0.306, 0.024),
                (-0.103, 0.433, 0.321, 0.024),
                (0.059, 0.413, 0.304, 0.026),
                (0.168, 0.257, 0.20, 0.020),
                (0.184, 0.237, 0.18, 0.022),
            ],
        )
        shell(
            m,
            blue,
            0,
            0.173,
            [(-0.134, 0.380, 0.254, 0.016), (-0.128, 0.397, 0.269, 0.020)],
        )
        glass = m.material(
            "Scanlined aqua phosphor", (1, 1, 1), 0.22, base="workroom-display.jpg"
        )
        m.materials[glass]["emissiveTexture"] = m.materials[glass][
            "pbrMetallicRoughness"
        ]["baseColorTexture"]
        m.materials[glass]["emissiveFactor"] = [0.35, 0.46, 0.40]
        m.quad(
            glass,
            [
                (0.179, 0.057, -0.1355),
                (-0.179, 0.057, -0.1355),
                (-0.179, 0.288, -0.1355),
                (0.179, 0.288, -0.1355),
            ],
        )
        m.box(brass, (0.130, 0.027, -0.130), (0.067, 0.009, 0.003))
        for x in [-0.157, -0.132, -0.108]:
            m.box(blue, (x, 0.026, -0.130), (0.017, 0.009, 0.004))
        for side in (-1, 1):
            for i in range(7):
                m.box(
                    dark,
                    (side * 0.209, 0.123 + i * 0.011, 0.009),
                    (0.003, 0.004, 0.073),
                )
        for i in range(9):
            m.box(blue, ((i - 4) * 0.021, 0.176, 0.185), (0.008, 0.067, 0.003))
    else:
        m.box(blue, (0, 0.011, 0.03), (0.347, 0.021, 0.231))
        rounded(m, ivory, (0, 0.052, 0.031), (0.430, 0.063, 0.246), 0.012)
        m.box(dark, (0.112, 0.051, -0.093), (0.119, 0.014, 0.005))
        m.box(brass, (-0.135, 0.054, -0.094), (0.064, 0.013, 0.003))
        circle_part(
            m,
            blue,
            (0, 0.083, 0.034),
            [(0, 0.100, 0.076), (0.014, 0.093, 0.061), (0.024, 0.068, 0.052)],
            24,
        )
        # Independent workstation keyboard, with staggered keys and its own cord.
        rounded(m, blue, (0, 0.017, -0.177), (0.418, 0.033, 0.145), 0.009)
        m.box(dark, (0, 0.033, -0.175), (0.396, 0.006, 0.125))
        for row in range(5):
            for col in range(16):
                if row == 0 and 4 <= col <= 9:
                    continue
                cc = key if col < 12 else teal
                if row == 4:
                    cc = teal if col % 4 else blue
                if col == 12 and row == 1:
                    cc = amber
                x = (col - 7.5) * 0.024 + (0.003 if row % 2 else 0)
                m.box(cc, (x, 0.040, -0.228 + row * 0.025), (0.020, 0.010, 0.019))
        m.box(key, (-0.028, 0.041, -0.228), (0.134, 0.010, 0.019))
        cable = [
            (0.159, 0.012, -0.109),
            (0.177, 0.008, -0.090),
            (0.217, 0.006, -0.075),
            (0.221, 0.006, -0.030),
            (0.199, 0.006, -0.006),
            (0.194, 0.017, 0.007),
        ]
        for a, b in pairwise(cable):
            rod(m, dark, a, b, 0.003, 0.003, 8)
    return m


def numeral(folder, value):
    m = Model(f"workroom-digit-{value}", folder)
    phosphor = m.material("Warm phosphor digits", (0.80, 0.94, 0.69), 0.56)
    m.materials[phosphor]["emissiveFactor"] = [0.42, 0.61, 0.31]
    # Local positive X is the viewer's left side of the glass.
    segments = [
        (0, 0.027, 0.029, 0.006),
        (-0.016, 0.014, 0.005, 0.023),
        (-0.016, -0.014, 0.005, 0.023),
        (0, -0.027, 0.029, 0.006),
        (0.016, -0.014, 0.005, 0.023),
        (0.016, 0.014, 0.005, 0.023),
        (0, 0, 0.029, 0.006),
    ]
    for index in [
        "012345",
        "12",
        "01643",
        "01236",
        "5126",
        "05623",
        "056432",
        "012",
        "0123456",
        "012356",
    ][value]:
        x, y, w, h = segments[int(index)]
        m.box(phosphor, (x, y, 0), (w, h, 0.0004))
    return m


def maple(folder):
    m = Model("workroom-desk-maple", folder)
    stone = m.material("Midnight indigo glazed folded dish", (0.10, 0.22, 0.30), 0.24)
    gold = m.material("Uncovered cinnamon stoneware foot", (0.55, 0.32, 0.18), 0.65)
    bark = m.material("Weathered grey-brown bark", (0.32, 0.27, 0.20), 0.91)
    moss = m.material("Moss bed", (0.35, 0.43, 0.22), 0.96)
    leaves = [
        m.material(name, col, 0.88)
        for name, col in [
            ("Olive lower leaves", (0.27, 0.35, 0.16)),
            ("Gamboge autumn leaves", (0.71, 0.46, 0.16)),
            ("Burnished red upper leaves", (0.62, 0.25, 0.14)),
            ("Sunlit yellow-green leaves", (0.64, 0.64, 0.27)),
        ]
    ]
    for x in (-0.110, 0.110):
        for z in (-0.054, 0.054):
            m.box(gold, (x, 0.011, z), (0.043, 0.022, 0.036))
    circle_part(
        m,
        stone,
        (0, 0, 0),
        [
            (0.020, 0.140, 0.084),
            (0.028, 0.153, 0.090),
            (0.074, 0.178, 0.107),
            (0.080, 0.185, 0.111),
            (0.090, 0.184, 0.110),
            (0.092, 0.168, 0.094),
        ],
        32,
    )
    circle_part(
        m,
        moss,
        (0, 0.090, 0),
        [(0, 0.164, 0.091), (0.011, 0.143, 0.070), (0.017, 0.058, 0.038)],
        24,
    )
    trunk = [
        (-0.079, 0.100, 0.006),
        (-0.038, 0.167, -0.009),
        (0.012, 0.240, 0.013),
        (-0.005, 0.310, 0.004),
        (0.044, 0.393, -0.003),
        (0.021, 0.477, 0.004),
    ]
    for i, (a, b) in enumerate(pairwise(trunk)):
        rod(m, bark, a, b, 0.027 - i * 0.004, 0.022 - i * 0.004, 10)
    for j in range(7):
        a = 2 * pi * j / 7
        rod(
            m,
            bark,
            trunk[1],
            (-0.052 + 0.086 * cos(a), 0.105, 0.065 * sin(a)),
            0.015,
            0.002,
            8,
        )
    rng = Random(64917)
    fans = [
        (1, -0.180, 0.257, 0.011, 0.105),
        (2, 0.140, 0.294, -0.040, 0.114),
        (3, -0.095, 0.369, -0.052, 0.098),
        (3, 0.131, 0.385, 0.054, 0.077),
        (4, -0.052, 0.439, 0.031, 0.083),
        (5, 0.051, 0.493, 0.004, 0.073),
    ]
    for j, (node, x, y, z, radius) in enumerate(fans):
        a = trunk[node]
        elbow = ((a[0] + x) / 2, y - 0.059, (a[2] + z) / 2)
        rod(m, bark, a, elbow, 0.011, 0.008, 8)
        for k in range(10):
            theta = 2 * pi * k / 10 + rng.uniform(-0.18, 0.18)
            rr = radius * rng.uniform(0.58, 1)
            tip = (
                x + rr * cos(theta),
                y + rng.uniform(-0.012, 0.014),
                z + 0.65 * rr * sin(theta),
            )
            rod(m, bark, elbow, tip, 0.005, 0.0016, 6)
            for n in range(8):
                cx = tip[0] + rng.uniform(-0.028, 0.028)
                cy = tip[1] + rng.uniform(-0.006, 0.023)
                cz = tip[2] + rng.uniform(-0.018, 0.018)
                size = rng.uniform(0.011, 0.023)
                leaf = leaves[(j + k + n // 3) % len(leaves)]
                # Two pitched blades form one pointed leaf with a distinct central rib.
                p = (cx - size, cy, cz)
                q = (cx + size, cy + 0.004, cz + 0.001)
                s = (cx, cy + 0.005, cz)
                u = (cx, cy, cz - size * 0.52)
                v = (cx, cy + 0.002, cz + size * 0.47)
                m.quad(leaf, [p, s, q, u])
                m.quad(leaf, [p, v, q, s])
    return m


def thrown_set(folder):
    m = Model("workroom-table-ceramics", folder)
    clay = m.material("Warm buff foot rings", (0.66, 0.42, 0.25), 0.74)
    rust = m.material("Iron red glaze", (0.67, 0.25, 0.14), 0.29)
    ivory = m.material("Ash white slip", (0.83, 0.77, 0.61), 0.32)
    blue = m.material("Cobalt brushwork", (0.17, 0.34, 0.43), 0.29)

    def vessel(x, z, profile, col):
        circle_part(m, col, (x, 0, z), [(y, r, r) for y, r in profile], 32)

    vessel(-0.075, 0.018, [(0, 0.052), (0.014, 0.058), (0.023, 0.056)], clay)
    vessel(
        -0.075,
        0.018,
        [
            (0.020, 0.057),
            (0.040, 0.076),
            (0.103, 0.096),
            (0.145, 0.084),
            (0.174, 0.051),
            (0.226, 0.039),
            (0.234, 0.049),
            (0.243, 0.050),
            (0.244, 0.041),
            (0.225, 0.034),
            (0.207, 0.032),
        ],
        rust,
    )
    for y, r in [(0.142, 0.087), (0.151, 0.079), (0.227, 0.042)]:
        vessel(-0.075, 0.018, [(y, r), (y + 0.004, r)], ivory)
    for a, b in pairwise(
        [
            (-0.003, 0.156, 0.018),
            (0.035, 0.179, 0.018),
            (0.052, 0.155, 0.018),
            (0.043, 0.117, 0.018),
            (0.008, 0.101, 0.018),
        ]
    ):
        rod(m, rust, a, b, 0.009, 0.008)
    vessel(0.091, -0.013, [(0, 0.038), (0.010, 0.043), (0.017, 0.042)], clay)
    vessel(
        0.091,
        -0.013,
        [
            (0.017, 0.042),
            (0.037, 0.064),
            (0.066, 0.079),
            (0.082, 0.084),
            (0.085, 0.080),
            (0.069, 0.074),
            (0.036, 0.047),
            (0.028, 0.032),
        ],
        ivory,
    )
    vessel(0.091, -0.013, [(0.067, 0.080), (0.073, 0.082)], blue)
    return m


def shelves(folder):
    m = bookcase(folder)
    m.name = "workroom-reference-shelf"
    slate = m.material("Ink blue enamel kick and flush crown", (0.21, 0.32, 0.35), 0.55)
    brass = m.material("Bevelled brass label holders", (0.63, 0.46, 0.24), 0.39, 0.59)
    card = m.material("Cream cotton index slips", (0.86, 0.80, 0.64), 0.79)
    for sign in (-1, 1):
        m.box(slate, (0, 0.056, sign * 0.232), (0.856, 0.074, 0.008))
        for h in (0.170, 0.660, 1.105, 1.442):
            m.box(brass, (0.314, h, sign * 0.244), (0.122, 0.029, 0.006))
            m.box(card, (0.314, h, sign * 0.248), (0.100, 0.018, 0.002))
    m.box(slate, (0, 1.748, 0), (0.909, 0.014, 0.492))
    return m


def desk_tray(folder):
    m = docket(folder)
    m.name = "workroom-correspondence"
    black = m.material("Ebonite stamp knob", (0.14, 0.18, 0.17), 0.43)
    wood = m.material("Stamp handle varnish", (0.52, 0.28, 0.14), 0.41)
    m.box(black, (0.067, 0.032, 0.021), (0.051, 0.012, 0.037))
    circle_part(
        m,
        wood,
        (0.067, 0.038, 0.021),
        [
            (0, 0.011, 0.009),
            (0.018, 0.009, 0.008),
            (0.026, 0.018, 0.013),
            (0.036, 0.017, 0.014),
            (0.040, 0.010, 0.008),
        ],
        16,
    )
    return m


def main():
    p = ArgumentParser(description=__doc__)
    p.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = p.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        stock_screen(folder)
        records(folder)
        textiles(folder)
        for m in [
            stock_register(folder, False),
            stock_register(folder, True),
            maple(folder),
            thrown_set(folder),
            desk_tray(folder),
            shelves(folder),
        ]:
            m.write(out)
        for v in range(10):
            numeral(folder, v).write(out)
    for orchard in (False, True):
        print_panel(out, orchard)


if __name__ == "__main__":
    main()
