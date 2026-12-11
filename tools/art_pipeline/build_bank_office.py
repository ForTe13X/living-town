"""Original bank-office twill, cloth partitions, lobby queuing rails and specimen bonsai."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_bank_fittings import veneers
from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from PIL import Image


def weave(folder):
    rng = Random(621945)
    for size, name, base, scale in [
        (384, "bank-tobacco-twill", (156, 128, 111), 32),
        (256, "bank-fabric-divider", (149, 161, 179), 16),
    ]:
        im = Image.new("RGB", (size, size))
        pixels = im.load()
        for y in range(size):
            for x in range(size):
                # A reversing twill advances one thread per pick. A softly repeated
                # tonal chevron remains visible after the game generates mip levels.
                direction = 1 if (x // scale) % 2 == 0 else -1
                diagonal = (x + direction * y) % (scale // 2)
                twill = 5.2 * cos(diagonal / (scale // 2) * 2 * pi)
                rib = 3.2 * sin((x + direction * y) * pi / 2) + 1.6 * sin(y * pi / 3)
                delta = round(twill + rib + rng.uniform(-3.4, 3.4))
                pixels[x, y] = tuple(v + delta for v in base)
        if name.endswith("twill"):
            im.save(folder / (name + ".png"))
        else:
            im.save(folder / (name + ".jpg"), quality=95)


def divider(folder, post):
    m = Model("bank-divider-" + ("post" if post else "panel"), folder)
    metal = m.material("Anodized aluminium uprights", (0.56, 0.60, 0.61), 0.36, 0.65)
    dark = m.material("Rubber feet", (0.12, 0.14, 0.15), 0.73)
    if post:
        m.box(metal, (0, 0.671, 0), (0.040, 1.267, 0.061))
        m.box(metal, (0, 0.035, 0), (0.073, 0.046, 0.385))
        for sign in [-1, 1]:
            m.box(dark, (0, 0.013, sign * 0.163), (0.075, 0.023, 0.060))
    else:
        cloth = m.material(
            "Steel-blue woven acoustic cloth",
            (0.81, 0.85, 0.92),
            0.90,
            base="bank-fabric-divider.jpg",
        )
        m.box(cloth, (0, 0.712, 0), (0.988, 1.119, 0.059))
        for y in [0.145, 1.279]:
            m.box(metal, (0, y, 0), (0.999, 0.031, 0.067))
    return m


def queue(folder, post):
    m = Model("bank-queue-" + ("post" if post else "rail"), folder)
    bronze = m.material("Patinated bronze", (0.38, 0.27, 0.17), 0.37, 0.57)
    oak = m.material(
        "Rounded mahogany handrail", (0.51, 0.36, 0.30), 0.43, base="quarter-cut.jpg"
    )
    if post:
        circle_part(
            m,
            bronze,
            (0, 0, 0),
            [
                (0, 0.082, 0.082),
                (0.015, 0.084, 0.084),
                (0.043, 0.047, 0.047),
                (0.068, 0.026, 0.026),
            ],
            16,
        )
        rod(m, bronze, (0, 0.066, 0), (0, 0.827, 0), 0.026, 0.021, 12)
        circle_part(
            m,
            bronze,
            (0, 0.815, 0),
            [(0, 0.036, 0.036), (0.018, 0.038, 0.038), (0.042, 0.022, 0.022)],
            14,
        )
    else:
        rod(m, oak, (-0.50, 0.814, 0), (0.50, 0.814, 0), 0.032, 0.032, 14)
    return m


def bonsai(folder):
    m = Model("bank-trained-juniper", folder)
    rng = Random(618221)
    glaze = m.material("Speckled blue celadon stoneware", (0.18, 0.315, 0.324), 0.31)
    rim = m.material("Fired ochre lip", (0.48, 0.36, 0.22), 0.44)
    soil = m.material("Dark planted soil", (0.16, 0.13, 0.08), 0.98)
    moss = m.material("Moss and akadama", (0.28, 0.36, 0.18), 0.93)
    bark = m.material("Furrowed live juniper bark", (0.32, 0.22, 0.14), 0.85)
    bleached = m.material("Weathered bark ridges", (0.48, 0.38, 0.26), 0.84)
    foliage = [
        m.material(label, c, 0.91)
        for label, c in [
            ("Inner foliage shadow", (0.075, 0.184, 0.125)),
            ("Mature needles", (0.123, 0.268, 0.155)),
            ("Sun-facing needles", (0.202, 0.362, 0.201)),
            ("Fresh growth", (0.284, 0.424, 0.235)),
        ]
    ]
    for dx in (-0.112, 0.112):
        for dz in (-0.072, 0.072):
            m.box(glaze, (dx, 0.014, dz), (0.048, 0.029, 0.043))
    circle_part(
        m,
        glaze,
        (0, 0, 0),
        [
            (0.025, 0.137, 0.095),
            (0.034, 0.149, 0.104),
            (0.091, 0.180, 0.126),
            (0.101, 0.187, 0.130),
        ],
        32,
    )
    circle_part(
        m,
        rim,
        (0, 0, 0),
        [(0.101, 0.188, 0.131), (0.109, 0.187, 0.130), (0.113, 0.173, 0.117)],
        32,
    )
    circle_part(m, soil, (0, 0, 0), [(0.110, 0.171, 0.116), (0.114, 0.165, 0.110)], 28)
    for _ in range(17):
        theta = rng.uniform(0, 2 * pi)
        r = sqrt(rng.random())
        x, z = 0.116 * r * cos(theta), 0.090 * r * sin(theta)
        size = rng.uniform(0.009, 0.022)
        circle_part(
            m,
            moss,
            (x, 0.113, z),
            [(0, size, size * 0.77), (size * 0.2, size * 0.81, size * 0.62)],
            8,
        )
    trunk = [
        (-0.051, 0.111, -0.004),
        (-0.069, 0.179, 0.008),
        (-0.039, 0.234, 0.021),
        (0.045, 0.297, 0.016),
        (0.068, 0.347, -0.006),
        (0.037, 0.401, -0.019),
        (0.068, 0.456, 0.004),
        (0.052, 0.494, 0.014),
    ]
    for i, (a, b) in enumerate(pairwise(trunk)):
        rad = [0.035, 0.032, 0.027, 0.022, 0.018, 0.015, 0.010][i]
        rod(m, bark, a, b, rad, rad * 0.81, 12)

        def shari(v, radius=rad):
            return (v[0] - radius * 0.64, v[1] + 0.003, v[2] - radius * 0.43)

        rod(m, bleached, shari(a), shari(b), rad * 0.19, rad * 0.11, 6)
    for i in range(9):
        t = i * 2 * pi / 9
        root = (-0.049 + 0.105 * cos(t), 0.116, -0.004 + 0.085 * sin(t))
        rod(m, bark, trunk[1], root, 0.018, 0.004, 8)
    # Build deep, staggered pads with room between them to see the trained trunk.
    for j, (node, c, rx, rz) in enumerate(
        [
            (2, (-0.183, 0.276, -0.013), 0.114, 0.087),
            (3, (0.164, 0.315, 0.047), 0.119, 0.084),
            (4, (0.121, 0.354, -0.095), 0.082, 0.075),
            (4, (-0.087, 0.383, 0.012), 0.126, 0.080),
            (5, (0.146, 0.431, -0.015), 0.082, 0.071),
            (6, (-0.027, 0.450, -0.040), 0.071, 0.065),
            (7, (0.055, 0.504, 0.025), 0.098, 0.074),
        ]
    ):
        x, y, z = c
        elbow = ((x + trunk[node][0]) * 0.50, y - 0.049, (z + trunk[node][2]) * 0.5)
        rod(m, bark, trunk[node], elbow, 0.013, 0.009, 9)
        rod(m, bark, elbow, c, 0.009, 0.005, 8)
        # Broad lumpy, blue-green inner pad with multiple sunward tips. These overlap at
        # normal camera distance while keeping an uneven perimeter in silhouette.
        for k in range(13):
            theta = rng.uniform(0, 2 * pi)
            radius = rng.random() ** 0.61
            px = x + radius * rx * cos(theta)
            pz = z + radius * rz * sin(theta)
            py = y + 0.021 * (1 - radius) + rng.uniform(-0.007, 0.006)
            width = rng.uniform(0.026, 0.043)
            height = rng.uniform(0.024, 0.039)
            circle_part(
                m,
                foliage[(j + k) % 2],
                (px, py, pz),
                [
                    (-height * 0.46, width * 0.53, width * 0.43),
                    (0, width, width * 0.76),
                    (height * 0.51, width * 0.86, width * 0.63),
                    (height * 0.82, width * 0.36, width * 0.33),
                ],
                8,
            )
            for t in range(2):
                cx = px + rng.uniform(-0.015, 0.016)
                cz = pz + rng.uniform(-0.011, 0.014)
                circle_part(
                    m,
                    foliage[2 + (k + t) % 4 // 3],
                    (cx, py + height * 0.57, cz),
                    [
                        (0, width * 0.45, width * 0.38),
                        (height * 0.31, width * 0.50, width * 0.39),
                        (height * 0.61, width * 0.18, width * 0.18),
                    ],
                    6,
                )
    return m


def visitor_table(folder):
    m = Model("bank-visitor-table", folder)
    grain = m.material(
        "Varnished warm cherry", (0.64, 0.50, 0.43), 0.49, base="quarter-cut.jpg"
    )
    edge = m.material("Dark hardwood apron", (0.27, 0.17, 0.118), 0.55)
    m.box(grain, (0, 0.752, 0), (0.998, 0.055, 0.750))
    for x in [-0.429, 0.429]:
        for z in [-0.291, 0.291]:
            m.box(edge, (x, 0.364, z), (0.069, 0.725, 0.069))
        m.box(edge, (x, 0.663, 0), (0.054, 0.120, 0.583))
    for z in [-0.309, 0.309]:
        m.box(grain, (0, 0.667, z), (0.857, 0.119, 0.039))
    return m


def records(folder):
    m = Model("bank-records-shelf", folder)
    side = m.material(
        "Waxed dark quartersawn oak", (0.61, 0.52, 0.43), 0.50, base="quarter-cut.jpg"
    )
    inner = m.material(
        "Warm interior veneer", (0.72, 0.63, 0.52), 0.62, base="quarter-cut.jpg"
    )
    lip = m.material("Polished shelf lips", (0.42, 0.27, 0.158), 0.48)
    m.box(side, (0, 0.111, 0.014), (0.86, 0.222, 0.433))
    m.box(inner, (0, 0.95, 0.205), (0.84, 1.67, 0.032))
    for x in [-0.427, 0.427]:
        m.box(side, (x, 0.909, 0), (0.044, 1.814, 0.475))
        m.box(lip, (x, 0.910, -0.238), (0.047, 1.810, 0.016))
    for y in [0.272, 0.712, 1.152, 1.591, 1.827]:
        m.box(inner, (0, y - 0.019, 0), (0.821, 0.038, 0.448))
        m.box(lip, (0, y - 0.022, -0.224), (0.832, 0.035, 0.023))
    m.box(side, (0, 1.847, 0), (0.931, 0.044, 0.493))
    return m


def main():
    p = ArgumentParser(description=__doc__)
    p.add_argument("--models", type=Path, default=ROOT / "assets/kits/models")
    p.add_argument("--surfaces", type=Path, default=ROOT / "assets/kits/surfaces")
    args = p.parse_args()
    args.models.mkdir(parents=True, exist_ok=True)
    args.surfaces.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        f = Path(tmp)
        veneers(f)
        weave(f)
        (args.surfaces / "bank-tobacco-twill.png").write_bytes(
            (f / "bank-tobacco-twill.png").read_bytes()
        )
        for model in [
            queue(f, False),
            queue(f, True),
            divider(f, False),
            divider(f, True),
            bonsai(f),
            visitor_table(f),
            records(f),
        ]:
            model.write(args.models)


if __name__ == "__main__":
    main()
