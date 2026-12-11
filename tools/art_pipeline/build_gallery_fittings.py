"""Build original motor-court check-in desk, CRT, bookcase, ledger and room ornaments."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model, cross, subtract, unit
from build_focal_furniture import shell
from build_parlor_seating import circle_part, rounded
from guest_linen import textiles
from PIL import Image, ImageDraw


def finishes(folder):
    textiles(folder)
    rng = Random(580311)
    # Printed check-in software, register digits and an open page of the bound arrivals ledger.
    im = Image.new("RGB", (384, 256), (22, 54, 54))
    d = ImageDraw.Draw(im)
    d.rectangle((12, 12, 372, 38), fill=(59, 99, 88))
    d.text((20, 20), "COURT   /   GUEST REGISTER", fill=(210, 231, 190))
    for x in [30, 166, 245, 307]:
        d.line((x, 51, x, 229), fill=(58, 96, 83), width=2)
    for y in range(58, 225, 24):
        d.line((20, y + 15, 364, y + 15), fill=(55, 91, 82))
        for x, maxw in [(38, 92), (175, 44), (254, 34), (313, 37)]:
            d.rectangle(
                (x, y + 6, x + rng.randint(9, maxw), y + 9), fill=(138, 179, 150)
            )
    for y in range(0, 256, 4):
        d.line((0, y, 384, y), fill=(31, 58, 55))
    im.save(folder / "register-crt.jpg", quality=95)
    im = Image.new("RGB", (384, 256), (224, 216, 187))
    d = ImageDraw.Draw(im)
    for y in range(30, 245, 16):
        d.line((8, y, 376, y), fill=(155, 165, 152))
        for x in [27, 119, 228, 305]:
            pts = [
                (x + i * 3, y - 3 + rng.randint(-2, 2))
                for i in range(rng.randint(4, 14))
            ]
            d.line(pts, fill=(88, 96, 88), width=1)
    for x in [20, 101, 204, 299]:
        d.line((x, 13, x, 248), fill=(183, 136, 121))
    d.text((24, 9), "ARRIVALS", fill=(79, 94, 82))
    im.save(folder / "guest-register.jpg", quality=95)


def rod(m, mat, a, b, ra, rb, n=10):
    axis = unit(subtract(b, a))
    ref = (0, 0, 1) if abs(axis[2]) < 0.85 else (1, 0, 0)
    u = unit(cross(axis, ref))
    v = unit(cross(axis, u))

    def point(c, r, i):
        t = 2 * pi * i / n
        return tuple(c[k] + r * (u[k] * cos(t) + v[k] * sin(t)) for k in range(3))

    for i in range(n):
        m.quad(
            mat,
            [
                point(a, ra, i),
                point(a, ra, i + 1),
                point(b, rb, i + 1),
                point(b, rb, i),
            ],
        )


def counter(folder, light):
    m = Model("gallery-counter-" + ("laminate" if light else "oak"), folder)
    wood = m.material("Quartered oak", (0.94, 0.89, 0.76), 0.55, base="guest-oak.jpg")
    cream = m.material("Pale melamine", (0.69, 0.73, 0.67), 0.45)
    edge = m.material("Walnut edge", (0.156, 0.112, 0.075), 0.50)
    brass = m.material("Brushed brass", (0.49, 0.38, 0.20), 0.36, 0.60)
    top = m.material(
        "Polished counter",
        (0.72, 0.74, 0.66) if light else (0.45, 0.34, 0.206),
        0.34,
        base=None if light else "guest-oak.jpg",
    )
    panel = cream if light else wood
    m.box(edge, (0, 0.059, 0), (0.827, 0.118, 0.576))
    m.box(panel, (0, 0.453, 0.031), (0.886, 0.736, 0.585))
    for side in [-1, 1]:
        m.box(panel, (side * 0.444, 0.479, 0), (0.038, 0.792, 0.658))
        m.box(edge, (side * 0.415, 0.46, -0.294), (0.034, 0.713, 0.028))
    # Genuine counter front with an inset field, foot rail and a chamfered reveal.
    m.box(edge, (0, 0.459, -0.284), (0.832, 0.602, 0.041))
    m.box(panel, (0, 0.46, -0.310), (0.755, 0.524, 0.031))
    for x in [-0.351, 0, 0.351]:
        m.box(panel, (x, 0.463, -0.336), (0.016, 0.479, 0.014))
    for x in [-0.32, 0.32]:
        rod(m, brass, (x, 0.15, -0.305), (x, 0.15, -0.372), 0.013, 0.013)
    rod(m, brass, (-0.39, 0.15, -0.369), (0.39, 0.15, -0.369), 0.019, 0.019)
    rounded(m, top, (0, 0.843, 0), (0.963, 0.056, 0.707), 0.018)
    m.box(edge, (0, 0.804, 0), (0.922, 0.024, 0.672))
    return m


def terminal(folder, till):
    m = Model("gallery-" + ("register" if till else "terminal"), folder)
    case = m.material(
        "Warm injection-moulded case",
        (0.62, 0.65, 0.56) if not till else (0.41, 0.48, 0.45),
        0.57,
    )
    grey = m.material("Shadowed plastic", (0.15, 0.19, 0.18), 0.62)
    metal = m.material("Brushed steel", (0.49, 0.51, 0.46), 0.36, 0.55)
    key = m.material("Moulded key caps", (0.72, 0.72, 0.59), 0.65)
    green = m.material("Phosphor glass", (1, 1, 1), 0.22, base="register-crt.jpg")
    m.materials[green]["emissiveTexture"] = m.materials[green]["pbrMetallicRoughness"][
        "baseColorTexture"
    ]
    m.materials[green]["emissiveFactor"] = [0.23, 0.34, 0.28]
    if till:
        rounded(m, grey, (0, 0.044, 0), (0.339, 0.082, 0.259), 0.010)
        m.box(case, (0, 0.111, 0.010), (0.307, 0.055, 0.216))
        m.box(metal, (0, 0.044, -0.132), (0.28, 0.041, 0.009))
        m.box(grey, (0.075, 0.046, -0.140), (0.020, 0.016, 0.009))
        shell(
            m,
            case,
            0,
            0.185,
            [
                (-0.044, 0.240, 0.131, 0.015),
                (0.055, 0.259, 0.14, 0.016),
                (0.099, 0.226, 0.124, 0.015),
            ],
        )
        m.quad(
            green,
            [
                (-0.105, 0.138, -0.046),
                (-0.105, 0.235, -0.046),
                (0.105, 0.235, -0.046),
                (0.105, 0.138, -0.046),
            ],
        )
        for r in range(3):
            for c in range(8):
                m.box(
                    key,
                    ((c - 3.5) * 0.025, 0.140, -0.121 + r * 0.021),
                    (0.019, 0.014, 0.016),
                )
        paper = m.material("Receipt paper", (0.88, 0.86, 0.75), 0.92)
        m.box(paper, (0.106, 0.169, 0.05), (0.047, 0.102, 0.003))
    else:
        rounded(m, case, (0, 0.043, 0), (0.389, 0.079, 0.255), 0.009)
        m.box(grey, (0.10, 0.041, -0.130), (0.091, 0.013, 0.008))
        circle_part(
            m, grey, (0, 0.081, 0.036), [(0, 0.091, 0.062), (0.024, 0.087, 0.055)], 16
        )
        shell(
            m,
            case,
            0,
            0.225,
            [
                (-0.113, 0.316, 0.239, 0.021),
                (-0.089, 0.336, 0.259, 0.021),
                (0.072, 0.327, 0.25, 0.021),
                (0.157, 0.214, 0.179, 0.018),
            ],
        )
        shell(
            m,
            grey,
            0,
            0.225,
            [(-0.117, 0.278, 0.201, 0.012), (-0.113, 0.285, 0.211, 0.013)],
        )
        m.quad(
            green,
            [
                (-0.131, 0.134, -0.118),
                (-0.131, 0.315, -0.118),
                (0.131, 0.315, -0.118),
                (0.131, 0.134, -0.118),
            ],
        )
        for r in range(5):
            m.box(grey, (0.161, 0.197 + r * 0.014, 0.030), (0.008, 0.004, 0.098))
        m.box(case, (0, 0.021, -0.181), (0.291, 0.039, 0.100))
        for r in range(4):
            for c in range(12):
                m.box(
                    key,
                    ((c - 5.5) * 0.022, 0.043, -0.220 + r * 0.021),
                    (0.017, 0.010, 0.015),
                )
    return m


def ledger(folder):
    m = Model("gallery-ledger", folder)
    leather = m.material("Worn book cloth", (0.113, 0.199, 0.176), 0.86)
    paper = m.material("Book block", (0.82, 0.76, 0.60), 0.91)
    ruled = m.material(
        "Ruled arrivals ledger", (1, 1, 1), 0.91, base="guest-register.jpg"
    )
    ink = m.material("Lacquered fountain pen", (0.078, 0.108, 0.11), 0.44)
    brass = m.material("Nib and clip", (0.63, 0.47, 0.22), 0.33, 0.62)
    m.box(leather, (0, 0.010, 0), (0.227, 0.019, 0.177))
    m.box(paper, (0, 0.025, 0), (0.214, 0.019, 0.161))
    for sign in [-1, 1]:
        x = sign * 0.107
        points = [
            (0, 0.034, -0.079),
            (0, 0.034, 0.079),
            (x, 0.038, 0.079),
            (x, 0.038, -0.079),
        ]
        m.quad(ruled, points if sign > 0 else list(reversed(points)))
    rod(m, ink, (0.058, 0.043, -0.057), (0.092, 0.043, 0.047), 0.003, 0.004)
    rod(m, brass, (0.092, 0.043, 0.047), (0.095, 0.043, 0.059), 0.004, 0.0)
    return m


def bookcase(folder):
    m = Model("gallery-bookcase", folder)
    oak = m.material(
        "Varnished shelf oak", (0.96, 0.93, 0.81), 0.48, base="guest-oak.jpg"
    )
    shadow = m.material("Dark shelf backing", (0.232, 0.164, 0.107), 0.81)
    # Narrow retaining rails and corner uprights leave the collection visible on both sides.
    for x in [-0.367, 0.367]:
        m.box(oak, (x, 0.906, 0.214), (0.047, 1.560, 0.036))
    for h in [0.229, 0.719, 1.164, 1.501]:
        m.box(oak, (0, h, 0.215), (0.815, 0.063, 0.032))
    for x in [-0.420, 0.420]:
        m.box(oak, (x, 0.900, 0), (0.045, 1.619, 0.462))
    for h in [0.170, 0.660, 1.105, 1.442, 1.692]:
        m.box(oak, (0, h, 0.002), (0.867, 0.042, 0.472))
        m.box(shadow, (0, h - 0.008, -0.235), (0.874, 0.023, 0.012))
    m.box(oak, (0, 0.081, 0), (0.867, 0.154, 0.459))
    m.box(oak, (0, 1.723, 0), (0.903, 0.045, 0.488))
    return m


def oak_bonsai(folder):
    m = Model("gallery-miniature-tree", folder)
    rng = Random(58034)
    glaze = m.material("Satin oxblood glaze", (0.35, 0.103, 0.069), 0.25, 0.08)
    rim = m.material("Stoneware lip", (0.48, 0.293, 0.134), 0.45)
    soil = m.material("Dark potting soil", (0.09, 0.076, 0.052), 0.97)
    bark = m.material("Aged, fluted bark", (0.291, 0.212, 0.123), 0.91)
    leaves = [
        m.material("Leaf tone " + str(i), rgb, 0.83)
        for i, rgb in enumerate(
            [
                (0.105, 0.256, 0.137),
                (0.17, 0.359, 0.160),
                (0.267, 0.406, 0.186),
                (0.24, 0.301, 0.112),
            ]
        )
    ]
    for x in [-0.075, 0.075]:
        m.box(glaze, (x, 0.009, 0), (0.040, 0.018, 0.106))
    circle_part(
        m,
        glaze,
        (0, 0.018, 0),
        [(0, 0.086, 0.062), (0.014, 0.111, 0.081), (0.065, 0.132, 0.094)],
        30,
    )
    circle_part(
        m,
        rim,
        (0, 0.076, 0),
        [(0, 0.133, 0.095), (0.010, 0.135, 0.096), (0.014, 0.126, 0.088)],
        30,
    )
    circle_part(m, soil, (0, 0.090, 0), [(0, 0.122, 0.086), (0.003, 0.116, 0.081)], 24)
    trunk = [
        (-0.04, 0.09, 0.004),
        (-0.06, 0.169, 0.013),
        (-0.013, 0.232, 0.037),
        (0.038, 0.287, -0.004),
        (0.019, 0.352, -0.033),
        (0.061, 0.425, -0.034),
    ]
    for i, (a, b) in enumerate(pairwise(trunk)):
        rod(m, bark, a, b, 0.022 - i * 0.003, 0.020 - i * 0.003, 10)
    for i in range(7):
        t = i * 2 * pi / 7
        rod(
            m,
            bark,
            (-0.043, 0.118, 0.011),
            (-0.04 + 0.076 * cos(t), 0.098, 0.052 * sin(t)),
            0.010,
            0.002,
        )
    for h, center, width in [
        (2, (-0.135, 0.263, 0.014), 0.093),
        (2, (0.094, 0.254, 0.042), 0.079),
        (3, (0.143, 0.318, -0.022), 0.081),
        (4, (-0.043, 0.372, -0.039), 0.073),
        (5, (0.059, 0.447, -0.033), 0.088),
    ]:
        x, y, z = center
        rod(m, bark, trunk[h], (x, y, z), 0.011, 0.004)
        for i in range(23):
            a = rng.uniform(0, 2 * pi)
            r = width * rng.random() ** 0.5
            px = x + r * cos(a)
            pz = z + r * 0.62 * sin(a)
            py = y + 0.014 * (1 - r / width)
            leaf = leaves[rng.randrange(4)]
            rad = rng.uniform(0.015, 0.026)
            circle_part(
                m,
                leaf,
                (px, py, pz),
                [
                    (0, rad * 0.41, rad * 0.38),
                    (0.012, rad, rad * 0.80),
                    (0.023, rad * 0.57, rad * 0.48),
                ],
                8,
            )
    return m


def pottery(folder):
    m = Model("gallery-stoneware", folder)
    glaze = m.material("Ash celadon glaze", (0.255, 0.459, 0.414), 0.22, 0.09)
    clay = m.material("Buff stoneware", (0.54, 0.338, 0.199), 0.76)
    slip = m.material("Iron slip bands", (0.153, 0.244, 0.251), 0.27)
    for x, z, s in [(-0.043, 0.032, 1.0), (0.072, -0.042, 0.53)]:
        circle_part(
            m,
            clay,
            (x, 0, z),
            [(0, 0.049 * s, 0.048 * s), (0.012 * s, 0.052 * s, 0.050 * s)],
            24,
        )
        rings = [
            (0.010, 0.046),
            (0.028, 0.066),
            (0.090, 0.079),
            (0.135, 0.074),
            (0.159, 0.047),
            (0.192, 0.033),
            (0.198, 0.040),
            (0.207, 0.040),
            (0.204, 0.032),
            (0.168, 0.028),
        ]
        circle_part(m, glaze, (x, 0, z), [(h * s, r * s, r * s) for h, r in rings], 32)
        for h, r in [(0.042, 0.071), (0.123, 0.077)]:
            circle_part(
                m,
                slip,
                (x, h * s, z),
                [(0, r * s, r * s), (0.005 * s, r * s, r * s)],
                32,
            )
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temporary:
        folder = Path(temporary)
        finishes(folder)
        for model in [
            counter(folder, False),
            counter(folder, True),
            terminal(folder, False),
            terminal(folder, True),
            ledger(folder),
            bookcase(folder),
            oak_bonsai(folder),
            pottery(folder),
        ]:
            model.write(out)


if __name__ == "__main__":
    main()
