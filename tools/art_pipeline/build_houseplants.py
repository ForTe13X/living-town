"""Build the original, metre-scale v65 houseplants. All plant origins are the pot's underside."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_focal_furniture import slab
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from houseplant_leaves import leaf_image, pot_image


FOLIAGE = {
    "snake": ((45, 87, 48), (180, 205, 117)),
    "evergreen": ((35, 79, 54), (189, 205, 167)),
    "dragon": ((37, 78, 45), (160, 185, 111)),
    "cast-iron": ((34, 73, 55), (118, 158, 107)),
    "ficus": ((34, 76, 52), (143, 179, 102)),
}
POTS = {
    "snake": ((0.92, 0.91, 0.84), 0.174, 0.283),
    "evergreen": ((0.53, 0.28, 0.17), 0.194, 0.271),
    "dragon": ((0.34, 0.47, 0.48), 0.205, 0.321),
    "cast-iron": ((0.78, 0.69, 0.44), 0.187, 0.263),
    "ficus": ((0.62, 0.57, 0.45), 0.208, 0.294),
}
TAU = 2 * pi
GOLDEN = pi * (3 - sqrt(5))


def flowerpot(m, tint, radius, height, small=False):
    # The shallow inner shoulder, compacted soil and foot ring are distinct surfaces.
    glaze = m.material(
        "Speckled fired slip", tint, 0.48 if not small else 0.33, base="kiln-slip.jpg"
    )
    foot = m.material("Unglazed pot foot", (0.47, 0.30, 0.19), 0.80)
    soil = m.material("Dark potting compost", (0.109, 0.082, 0.057), 0.98)
    aggregate = m.material("Horticultural grit", (0.46, 0.39, 0.29), 0.94)
    r, h = radius, height

    def turn(mat, rings):
        circle_part(m, mat, (0, 0, 0), [(y * h, w * r, w * r) for y, w in rings], 32)

    turn(foot, [(0, 0.68), (0.046, 0.69), (0.073, 0.76)])
    turn(
        glaze,
        [
            (0.072, 0.76),
            (0.15, 0.80),
            (0.74, 0.94),
            (0.83, 0.958),
            (0.86, 1),
            (0.97, 1),
            (1, 0.98),
            (1, 0.91),
            (0.943, 0.89),
        ],
    )
    turn(soil, [(0.931, 0.886), (0.944, 0.882), (0.950, 0.77)])
    rng = Random(round(radius * 1e5))
    for i in range(22 if not small else 10):
        a = TAU * rng.random()
        rr = 0.78 * r * sqrt(rng.random())
        w = r * rng.uniform(0.018, 0.049)
        circle_part(
            m,
            aggregate if i % 3 else foot,
            (rr * cos(a), 0.945 * h, rr * sin(a)),
            [(0, w, w * 0.82), (w * 0.54, w * 0.71, w * 0.56)],
            6,
        )
    return 0.95 * h


def leaf(m, mat, base, angle, reach, rise, droop, width, bend=0, blade="oval"):
    # Fold each blade along its axis. Continuous UVs put veins and margins in the right place.
    rows = []
    n = 9
    for i in range(n + 1):
        t = i / n
        if blade == "spear":
            weight = (0.55 + 0.47 * sin(pi * t)) * (1 - t**3.55)
        elif blade == "ribbon":
            weight = (0.58 + 0.45 * sin(pi * t)) * (1 - t**1.8)
        else:
            weight = max(0, sin(pi * t)) ** 0.74 * (1.15 - 0.30 * t)
        half = max(0.00045, width * weight * 0.5)
        a = angle + bend * t * t
        cx = base[0] + reach * t**1.28 * cos(a)
        cy = base[1] + rise * t - droop * t**2.7
        cz = base[2] + reach * t**1.28 * sin(a)
        # Some blades tilt in profile instead of presenting a flat horizontal sheet.
        edge_height = half * (0.21 + 0.22 * t)
        # Upright swords fold toward their radial axis, leaving a bright and a shaded face.
        fold = half * (0.38 + 0.17 * t) if blade == "spear" else 0
        ridge = (cx + fold * cos(a), cy + edge_height * 0.62, cz + fold * sin(a))
        side = (-sin(a), cos(a))
        rows.append(
            (
                (cx - half * side[0], cy - edge_height * 0.38, cz - half * side[1]),
                ridge,
                (cx + half * side[0], cy + edge_height * 0.16, cz + half * side[1]),
            )
        )
    for i, (a, b) in enumerate(pairwise(rows)):
        for j in (0, 1):
            # The helper maps bottom to V-max and top to V-min. Preserve one leaf texture end to end.
            m.quad(
                mat,
                [a[j], a[j + 1], b[j + 1], b[j]],
                (j * 0.5, 1 - (i + 1) / n, (j + 1) * 0.5, 1 - i / n),
            )


def leaf_glaze(m, name, tint):
    mat = m.material(
        name + " blade",
        tint,
        0.48 if name != "cast-iron" else 0.39,
        base=name + "-leaf.jpg",
    )
    m.materials[mat]["doubleSided"] = True
    return mat


def floor_plant(folder, name):
    m = Model("houseplant-" + name, folder)
    tint, r, h = POTS[name]
    y = flowerpot(m, tint, r, h)
    rng = Random(6514 + list(POTS).index(name))
    leaves = [leaf_glaze(m, name, tint) for tint in [(1, 1, 1), (0.82, 0.92, 0.84)]]
    stem = m.material("Green petioles", (0.25, 0.38, 0.21), 0.66)
    cane = m.material("Weathered cane", (0.37, 0.30, 0.20), 0.81)
    rings = m.material("Leaf scars", (0.54, 0.43, 0.28), 0.78)
    if name == "snake":
        # Three crowns of nested, thick spears. Central leaves rise nearly upright.
        for cluster, (x, z, scale) in enumerate(
            [(-0.043, 0.015, 1), (0.064, -0.025, 0.73), (0.015, 0.058, 0.65)]
        ):
            count = (7, 5, 4)[cluster]
            for j in range(count):
                a = j * GOLDEN + cluster * 1.74
                outer = j / (count - 1)
                reach = scale * (0.061 + 0.21 * outer) * rng.uniform(0.88, 1.14)
                rise = scale * (1.27 - 0.56 * outer) * rng.uniform(0.93, 1.06)
                root = (
                    x + 0.031 * outer * cos(a),
                    y - 0.004,
                    z + 0.031 * outer * sin(a),
                )
                leaf(
                    m,
                    leaves[(j + cluster) % 2],
                    root,
                    a,
                    reach,
                    rise,
                    0.03,
                    scale * (0.113 + 0.048 * outer),
                    rng.uniform(-0.29, 0.29),
                    "spear",
                )
    elif name == "dragon":
        for i, (x, z, height, angle) in enumerate(
            [
                (-0.052, -0.014, 0.76, 1.5),
                (0.043, 0.019, 0.52, 0.25),
                (-0.015, 0.055, 0.32, 2.95),
            ]
        ):
            crown = (x + 0.064 * cos(angle), y + height, z + 0.064 * sin(angle))
            elbow = (x - 0.017 * cos(angle), y + 0.73 * height, z - 0.018 * sin(angle))
            rod(
                m,
                cane,
                (x, y - 0.007, z),
                elbow,
                0.025 - i * 0.003,
                0.021 - i * 0.002,
                12,
            )
            rod(m, cane, elbow, crown, 0.021 - i * 0.002, 0.016, 12)
            for k in range(1, 8):
                f = k / 11
                xx = x + (elbow[0] - x) * f
                zz = z + (elbow[2] - z) * f
                yy = y + (elbow[1] - y) * f
                rad = 0.025 - i * 0.003 - 0.002 * f
                circle_part(
                    m,
                    rings,
                    (xx, yy, zz),
                    [
                        (0, rad + 0.0006, rad + 0.0006),
                        (0.005, rad + 0.0005, rad + 0.0005),
                    ],
                    12,
                )
            for j in range(24):
                a = j * GOLDEN + i * 1.41
                t = j / 23
                leaf(
                    m,
                    leaves[j % 2],
                    crown,
                    a,
                    (0.115 + 0.21 * t) * rng.uniform(0.89, 1.07),
                    0.40 - 0.19 * t,
                    0.08 + 0.35 * t,
                    0.030 + 0.014 * t,
                    rng.uniform(-0.40, 0.40),
                    "ribbon",
                )
    elif name == "ficus":
        stem_path = [
            (-0.026, y, 0),
            (0.001, y + 0.285, -0.011),
            (-0.018, y + 0.584, 0.012),
            (0.028, y + 0.845, 0.014),
            (0.004, y + 1.05, 0),
        ]
        for i, (a, b) in enumerate(pairwise(stem_path)):
            rod(m, cane, a, b, 0.021 - i * 0.004, 0.016 - i * 0.003, 10)
        # Twelve spreading limbs originate on the actual bent leader. Short lateral
        # twigs and descending tips give the fig a full, asymmetrical weeping crown.
        for i in range(12):
            angle = i * GOLDEN + 0.43
            t = i / 11
            start = y + 0.30 + 0.71 * t
            lo, hi = next(
                (a, b) for a, b in pairwise(stem_path) if a[1] <= start <= b[1]
            )
            u = (start - lo[1]) / (hi[1] - lo[1])
            base = tuple(a + (b - a) * u for a, b in zip(lo, hi))
            length = 0.20 + 0.114 * sin(pi * (0.12 + 0.82 * t)) - 0.072 * t
            ca, sa = cos(angle), sin(angle)
            elbow = (
                base[0] + length * 0.48 * ca,
                start + 0.104,
                base[2] + length * 0.48 * sa,
            )
            tip = (
                base[0] + length * ca,
                start + 0.137 - 0.017 * t,
                base[2] + length * sa,
            )
            rod(m, cane, base, elbow, 0.011 - 0.004 * t, 0.006, 8)
            rod(m, stem, elbow, tip, 0.006, 0.003, 8)
            for j in range(4):
                q = (j + 1) / 5
                branch = tuple(a + (b - a) * q for a, b in zip(elbow, tip))
                direction = angle + (-1 if j % 2 else 1) * rng.uniform(0.62, 1.21)
                reach = 0.049 + 0.022 * sin(pi * q)
                twig = (
                    branch[0] + reach * cos(direction),
                    branch[1] + 0.012 - 0.024 * q,
                    branch[2] + reach * sin(direction),
                )
                rod(m, stem, branch, twig, 0.0034, 0.0018, 6)
                leaf(
                    m,
                    leaves[(i + j) % 2],
                    twig,
                    direction,
                    0.092 + 0.018 * rng.random(),
                    0.058,
                    0.098,
                    0.065 + 0.014 * rng.random(),
                    (-1) ** j * 0.28,
                )
            leaf(m, leaves[i % 2], tip, angle, 0.110, 0.036, 0.102, 0.073, 0.21)
    else:
        evergreen = name == "evergreen"
        for i in range(23 if evergreen else 17):
            a = i * GOLDEN
            outer = i / (22 if evergreen else 16)
            start = (0.079 * outer * cos(a), y, 0.079 * outer * sin(a))
            s = (0.015 + 0.064 * outer) if evergreen else (0.029 + 0.076 * outer)
            tip = (
                start[0] + s * cos(a),
                y + (0.29 if evergreen else 0.40) * (1 - 0.53 * outer),
                start[2] + s * sin(a),
            )
            rod(m, stem, start, tip, 0.0065, 0.0035, 8)
            leaf(
                m,
                leaves[i % 2],
                tip,
                a,
                (0.19 + 0.12 * outer) * rng.uniform(0.86, 1.02),
                (0.31 if evergreen else 0.48) * rng.uniform(0.86, 1.12),
                0.12 + 0.20 * outer,
                (0.146 if evergreen else 0.109) * rng.uniform(0.8, 1.13),
                rng.uniform(-0.22, 0.22),
            )
    return m


def bonsai(folder):
    m = Model("houseplant-bonsai", folder)
    glaze = m.material("Midnight rectangular bonsai pot", (0.15, 0.22, 0.25), 0.31)
    foot = m.material("Red earthenware foot", (0.39, 0.25, 0.18), 0.70)
    earth = m.material("Moss over a mineral substrate", (0.26, 0.34, 0.18), 0.97)
    bark = m.material("Old pine bark", (0.34, 0.26, 0.18), 0.87)
    light = m.material("Fissured trunk ridge", (0.55, 0.45, 0.31), 0.86)
    needles = [
        m.material("Pine pad " + str(i), c, 0.83)
        for i, c in enumerate(
            [(0.10, 0.23, 0.15), (0.17, 0.34, 0.21), (0.31, 0.46, 0.25)]
        )
    ]
    for x in (-0.098, 0.098):
        for z in (-0.060, 0.060):
            m.box(foot, (x, 0.008, z), (0.038, 0.016, 0.032))
    slab(m, glaze, 0.071, 0.269, 0.176, 0.019, 0.057)
    slab(m, glaze, 0.083, 0.285, 0.189, 0.020, 0.014)
    slab(m, earth, 0.087, 0.254, 0.159, 0.012, 0.004)
    trunk = [
        (-0.047, 0.085, 0),
        (-0.065, 0.124, 0.004),
        (-0.037, 0.173, 0.010),
        (0.026, 0.215, 0.002),
        (0.046, 0.261, -0.010),
        (0.021, 0.301, -0.003),
        (0.036, 0.336, 0.008),
    ]
    for i, (a, b) in enumerate(pairwise(trunk)):
        rad = 0.020 - i * 0.0027
        rod(m, bark, a, b, rad, rad * 0.78, 10)
        rod(
            m,
            light,
            (a[0], a[1], a[2] - 0.87 * rad),
            (b[0], b[1], b[2] - 0.68 * rad),
            rad * 0.20,
            rad * 0.13,
            6,
        )
    rng = Random(65531)
    for i, (node, x, y, z, rx) in enumerate(
        [
            (2, -0.135, 0.182, 0.014, 0.073),
            (3, 0.095, 0.207, -0.018, 0.069),
            (3, 0.015, 0.248, 0.049, 0.062),
            (4, -0.062, 0.265, -0.006, 0.083),
            (4, 0.094, 0.289, 0.011, 0.054),
            (5, -0.014, 0.305, -0.035, 0.051),
            (6, 0.039, 0.345, 0.008, 0.060),
        ]
    ):
        elbow = ((x + trunk[node][0]) * 0.5, y - 0.031, z * 0.4)
        rod(m, bark, trunk[node], elbow, 0.010, 0.0065, 7)
        rod(m, bark, elbow, (x, y, z), 0.0068, 0.0032, 7)
        for j in range(16):
            a = j * GOLDEN
            t = sqrt(rng.random())
            c = (
                x + rx * t * cos(a),
                y + 0.011 * (1 - t) + rng.uniform(-0.004, 0.004),
                z + rx * 0.60 * t * sin(a),
            )
            rr = rng.uniform(0.014, 0.025)
            circle_part(
                m,
                needles[(i + j) % 2],
                c,
                [
                    (-0.007, rr * 0.61, rr * 0.48),
                    (0, rr, rr * 0.72),
                    (0.013, rr * 0.75, rr * 0.56),
                    (0.020, rr * 0.29, rr * 0.24),
                ],
                8,
            )
            if j % 2 == 0:
                circle_part(
                    m,
                    needles[2],
                    (c[0], c[1] + 0.013, c[2]),
                    [(0, rr * 0.54, rr * 0.42), (0.009, rr * 0.31, rr * 0.22)],
                    6,
                )
    return m


def petals(m, mat, center, angle, length, width, rise):
    # Fold a single corolla lobe toward the centre at its narrow base.
    x, y, z = center
    ca, sa = cos(angle), sin(angle)
    tip = (x + length * ca, y + rise, z + length * sa)
    a = (
        x + length * 0.58 * ca - width * sa,
        y + rise * 0.77,
        z + length * 0.58 * sa + width * ca,
    )
    b = (
        x + length * 0.58 * ca + width * sa,
        y + rise * 0.83,
        z + length * 0.58 * sa - width * ca,
    )
    m.quad(mat, [center, a, tip, b])


def tabletop(folder, name):
    m = Model("houseplant-" + name, folder)
    pots = {
        "violets": ((0.35, 0.47, 0.54), 0.099, 0.099),
        "flytrap": ((0.65, 0.34, 0.21), 0.088, 0.102),
        "roses": ((0.87, 0.80, 0.66), 0.105, 0.135),
        "orange": ((0.29, 0.46, 0.39), 0.110, 0.143),
        "cactus": ((0.68, 0.36, 0.20), 0.084, 0.092),
    }
    tint, r, h = pots[name]
    y = flowerpot(m, tint, r, h, True)
    green = leaf_glaze(m, "cast-iron", (0.87, 0.97, 0.76))
    stems = m.material("Stems and calyces", (0.24, 0.38, 0.18), 0.73)
    rng = Random(651730 + list(pots).index(name))
    if name == "cactus":
        wax = m.material("Prickly pear skin", (0.35, 0.52, 0.33), 0.56)
        cream = m.material("Spine cushions", (0.77, 0.72, 0.47), 0.86)
        # Upright flattened pads with smaller new lobes and pale areoles.
        for x, z, base, rx, rz, ht in [
            (0, 0, y, 0.043, 0.018, 0.116),
            (-0.045, 0.002, y + 0.063, 0.032, 0.016, 0.079),
            (0.039, 0.004, y + 0.080, 0.029, 0.014, 0.085),
            (0.048, 0.004, y + 0.158, 0.021, 0.010, 0.050),
        ]:
            circle_part(
                m,
                wax,
                (x, base, z),
                [
                    (0, rx * 0.33, rz * 0.46),
                    (0.25 * ht, rx * 0.83, rz * 0.89),
                    (0.68 * ht, rx, rz),
                    (ht * 0.92, rx * 0.68, rz * 0.71),
                    (ht, rx * 0.26, rz * 0.31),
                ],
                18,
            )
            for side in (-1, 1):
                for j in range(6):
                    px = x + rx * 0.39 * (1 if j % 2 else -1)
                    py = base + (0.23 + 0.1 * j) * ht
                    rod(
                        m,
                        cream,
                        (px, py, z + side * 0.92 * rz),
                        (px + 0.002, py + 0.004, z + side * (rz + 0.003)),
                        0.002,
                        0.0005,
                        5,
                    )
    elif name == "flytrap":
        lobe = m.material("Red traps and green hinges", (0.64, 0.23, 0.22), 0.59)
        rim = m.material("Lime trap margins", (0.59, 0.67, 0.30), 0.68)
        for mat in [lobe, rim]:
            m.materials[mat]["doubleSided"] = True
        for j in range(8):
            a = j * GOLDEN
            ca, sa = cos(a), sin(a)
            leaf(m, green, (0, y, 0), a, 0.067, 0.046, 0.015, 0.033, 0)
            hinge = (0.062 * ca, y + 0.033, 0.062 * sa)
            for side in (-1, 1):
                theta = a + 0.77 * side
                petals(m, lobe, hinge, theta, 0.048, 0.022, 0.027)
                for k in range(4):
                    t = (k - 1.5) * 0.007
                    tip = (
                        hinge[0] + 0.031 * cos(theta) - t * sin(theta),
                        hinge[1] + 0.023,
                        hinge[2] + 0.031 * sin(theta) + t * cos(theta),
                    )
                    rod(
                        m,
                        rim,
                        tip,
                        (tip[0] + 0.010 * ca, tip[1] + 0.013, tip[2] + 0.010 * sa),
                        0.0017,
                        0.0004,
                        5,
                    )
    else:
        colors = {
            "roses": [(0.69, 0.17, 0.21), (0.82, 0.29, 0.30)],
            "orange": [(0.88, 0.37, 0.078), (0.91, 0.57, 0.13)],
            "violets": [(0.45, 0.26, 0.62), (0.65, 0.42, 0.75)],
        }
        petals_mat = [
            m.material("Petal " + str(i), col, 0.73)
            for i, col in enumerate(colors[name])
        ]
        for mat in petals_mat:
            m.materials[mat]["doubleSided"] = True
        centre = m.material("Warm pollen", (0.85, 0.60, 0.20), 0.65)
        for i in range(14):
            a = GOLDEN * i
            if name == "violets":
                leaf(
                    m,
                    green,
                    (0, y, 0),
                    a,
                    0.073 + rng.random() * 0.038,
                    0.043,
                    0.029,
                    0.061,
                )
            else:
                level = (i % 5) / 5
                leaf(
                    m,
                    green,
                    (0.010 * cos(a), y + level * 0.12, 0.010 * sin(a)),
                    a,
                    0.072 + 0.021 * (1 - level),
                    0.062,
                    0.038,
                    0.046,
                )
        for j in range(9 if name == "violets" else 6):
            a = j * GOLDEN
            xx, zz = 0.071 * cos(a), 0.058 * sin(a)
            ht = (0.105 if name == "violets" else 0.245) * rng.uniform(0.68, 1.0)
            bud = (xx, y + ht, zz)
            rod(m, stems, (0.020 * cos(a), y, 0.020 * sin(a)), bud, 0.0032, 0.0022, 7)
            if name == "orange":
                # A miniature citrus on a fruiting stem, with a second leaf at its shoulder.
                leaf(
                    m,
                    green,
                    (xx, y + ht - 0.034, zz),
                    a + 0.9,
                    0.062,
                    0.025,
                    0.015,
                    0.036,
                )
                circle_part(
                    m,
                    petals_mat[j % 2],
                    bud,
                    [
                        (-0.015, 0.006, 0.006),
                        (-0.009, 0.014, 0.014),
                        (0.001, 0.017, 0.017),
                        (0.013, 0.010, 0.011),
                        (0.016, 0.004, 0.004),
                    ],
                    14,
                )
            else:
                radius = 0.022 if name == "violets" else 0.028
                for k in range(5):
                    ang = a + k * TAU / 5
                    petals(
                        m,
                        petals_mat[(j + k) % 2],
                        bud,
                        ang,
                        radius,
                        0.012,
                        0.008 if name == "violets" else 0.020,
                    )
                    if name == "roses":
                        petals(
                            m,
                            petals_mat[(j + k + 1) % 2],
                            (xx, y + ht + 0.006, zz),
                            ang + 0.51,
                            0.017,
                            0.009,
                            0.019,
                        )
                circle_part(
                    m,
                    centre,
                    (xx, y + ht + 0.005, zz),
                    [(0, 0.005, 0.005), (0.006, 0.003, 0.003)],
                    8,
                )
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temp:
        folder = Path(temp)
        pot_image(folder)
        for seed, (name, palette) in enumerate(FOLIAGE.items(), 65122):
            leaf_image(folder, name, seed, palette)
        for name in POTS:
            floor_plant(folder, name).write(out)
        bonsai(folder).write(out)
        for name in ["violets", "flytrap", "roses", "orange", "cactus"]:
            tabletop(folder, name).write(out)


if __name__ == "__main__":
    main()
