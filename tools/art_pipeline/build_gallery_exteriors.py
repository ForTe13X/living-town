"""Build an original potted weeping fig and vintage municipal bin at real gallery scale."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path
from random import Random

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part


def leaf(m, material, start, angle, length, droop):
    # A cupped pointed blade with a longitudinal ridge, not a camera-facing foliage card.
    x, y, z = start
    ca, sa = cos(angle), sin(angle)
    rows = []
    for travel, width, rise in [
        (0, 0.012, 0),
        (0.35, 0.17, 0.105),
        (0.64, 0.18, 0.10),
        (0.84, 0.10, 0.036),
        (1, 0.002, -0.10),
    ]:
        mid = (
            x + ca * travel * length,
            y + length * (rise - travel * travel * droop),
            z + sa * travel * length,
        )
        margin = length * width
        rows.append(
            [
                (mid[0] - sa * margin, mid[1] - 0.46 * margin, mid[2] + ca * margin),
                mid,
                (mid[0] + sa * margin, mid[1] - 0.32 * margin, mid[2] - ca * margin),
            ]
        )
    for near, far in pairwise(rows):
        for i in range(2):
            m.quad(material, [near[i], far[i], far[i + 1], near[i + 1]])


def tree(folder):
    m = Model("gallery-ficus", folder)
    clay = m.material("Burnished fired clay", (0.43, 0.21, 0.13), 0.69)
    glaze = m.material("Deep olive fluted glaze", (0.27, 0.37, 0.28), 0.35)
    slip = m.material("Waxed rim and throwing bands", (0.54, 0.46, 0.29), 0.41)
    soil = m.material("Loam", (0.13, 0.099, 0.059), 0.97)
    grit = m.material("Small pale gravel", (0.45, 0.38, 0.26), 0.83)
    wood = m.material("Warm grey ficus bark", (0.37, 0.31, 0.22), 0.85)
    new = m.material("New wood", (0.37, 0.39, 0.22), 0.79)
    foliage = [
        m.material("Glossy fig leaves " + str(i), rgb, 0.43)
        for i, rgb in enumerate(
            [
                (0.073, 0.184, 0.084),
                (0.099, 0.235, 0.103),
                (0.139, 0.292, 0.124),
                (0.186, 0.320, 0.133),
                (0.230, 0.358, 0.151),
            ]
        )
    ]
    for i in foliage:
        m.materials[i]["doubleSided"] = True
    circle_part(
        m,
        clay,
        (0, 0, 0),
        [(0, 0.192, 0.192), (0.022, 0.213, 0.213), (0.045, 0.201, 0.201)],
        32,
    )
    profile = [
        (0.036, 0.169, 0.169),
        (0.093, 0.184, 0.184),
        (0.302, 0.237, 0.237),
        (0.348, 0.242, 0.242),
        (0.356, 0.257, 0.257),
        (0.390, 0.256, 0.256),
        (0.397, 0.247, 0.247),
        (0.385, 0.221, 0.221),
        (0.352, 0.215, 0.215),
    ]
    circle_part(m, glaze, (0, 0, 0), profile, 40)
    for h, r in [(0.101, 0.189), (0.119, 0.194), (0.342, 0.246)]:
        circle_part(m, slip, (0, 0, 0), [(h, r, r), (h + 0.008, r, r)], 40)
    circle_part(m, soil, (0, 0, 0), [(0.356, 0.213, 0.213), (0.365, 0.217, 0.217)], 32)
    rng = Random(60072)
    for i in range(17):
        a = rng.uniform(0, 2 * pi)
        r = 0.18 * rng.random() ** 0.5
        m.box(
            grit if i % 4 == 0 else soil,
            (r * cos(a), 0.366, r * sin(a)),
            (0.016, 0.008, 0.012),
        )
    # Separate, branching leaders grow from different points in the planter.
    for stem in range(4):
        angle = stem * 2.399
        ca, sa = cos(angle), sin(angle)
        trunk = [
            (0.058 * ca, 0.361, 0.057 * sa),
            (0.043 * ca, 0.589, 0.052 * sa),
            (0.079 * ca, 0.817, 0.072 * sa),
            (0.078 * ca + 0.022, 0.984, 0.092 * sa),
            (0.123 * ca, 1.165 + 0.03 * stem, 0.104 * sa),
            (0.129 * ca, 1.347 + 0.03 * stem, 0.137 * sa),
        ]
        for i, (a, b) in enumerate(pairwise(trunk)):
            rod(m, wood, a, b, 0.024 - i * 0.0035, 0.021 - i * 0.0034, 10)
        for j in range(6):
            h = 0.752 + j * 0.103 + stem * 0.016
            base = (trunk[min(j, 5)][0], h, trunk[min(j, 5)][2])
            angle2 = angle + j * 1.82 + rng.uniform(-0.2, 0.2)
            reach = (0.145 + 0.046 * (1 - abs(j - 2) / 3)) * rng.uniform(0.92, 1.11)
            ca2, sa2 = cos(angle2), sin(angle2)
            # The ascending branch drops near its fine tip.
            path = [
                base,
                (base[0] + 0.35 * reach * ca2, h + 0.102, base[2] + 0.35 * reach * sa2),
                (base[0] + 0.77 * reach * ca2, h + 0.164, base[2] + 0.77 * reach * sa2),
                (base[0] + reach * ca2, h + 0.136, base[2] + reach * sa2),
            ]
            for k, (a, b) in enumerate(pairwise(path)):
                rod(
                    m,
                    wood if k == 0 else new,
                    a,
                    b,
                    0.011 - k * 0.003,
                    0.008 - k * 0.003,
                    8,
                )
                for t in [0.31, 0.77]:
                    start = tuple(
                        v + (end - v) * t for v, end in zip(a, b, strict=True)
                    )
                    direction = angle2 + (1 if t > 0.5 else -1) * rng.uniform(
                        0.52, 1.36
                    )
                    leaf(
                        m,
                        foliage[rng.randrange(len(foliage))],
                        start,
                        direction,
                        rng.uniform(0.125, 0.195),
                        rng.uniform(0.04, 0.36),
                    )
            leaf(m, foliage[(j + stem) % 5], path[-1], angle2, 0.14, 0.41)
    return m


def bin_model(folder):
    m = Model("gallery-litter-bin", folder)
    body = m.material(
        "Bottle green municipal enamel", (0.112, 0.221, 0.196), 0.43, 0.25
    )
    metal = m.material("Rolled zinc rim", (0.47, 0.51, 0.45), 0.37, 0.69)
    rib = m.material("Lighter rolled reinforcing ribs", (0.20, 0.33, 0.276), 0.42, 0.31)
    dark = m.material("Hinged aperture", (0.064, 0.09, 0.083), 0.66)
    badge = m.material("Enamel plaque", (0.66, 0.61, 0.44), 0.47)
    circle_part(
        m,
        dark,
        (0, 0, 0),
        [(0, 0.222, 0.222), (0.036, 0.242, 0.242), (0.069, 0.246, 0.246)],
        36,
    )
    circle_part(
        m,
        body,
        (0, 0, 0),
        [
            (0.042, 0.240, 0.240),
            (0.104, 0.257, 0.257),
            (0.513, 0.271, 0.271),
            (0.624, 0.279, 0.279),
            (0.654, 0.267, 0.267),
        ],
        36,
    )
    for i in range(21):
        a = i * 2 * pi / 21
        rod(
            m,
            rib,
            (0.251 * cos(a), 0.104, 0.251 * sin(a)),
            (0.276 * cos(a), 0.602, 0.276 * sin(a)),
            0.006,
            0.0065,
            6,
        )
    for y, r in [(0.091, 0.260), (0.611, 0.281), (0.647, 0.281)]:
        circle_part(
            m, metal, (0, 0, 0), [(y, r, r), (y + 0.012, r + 0.003, r + 0.003)], 36
        )
    circle_part(
        m,
        body,
        (0, 0, 0),
        [
            (0.651, 0.275, 0.275),
            (0.695, 0.264, 0.264),
            (0.734, 0.230, 0.230),
            (0.759, 0.184, 0.184),
            (0.765, 0.17, 0.17),
        ],
        36,
    )
    # The pivoted swing flap lies in the top of the domed lid.
    m.box(dark, (0, 0.770, 0), (0.251, 0.011, 0.150))
    m.box(rib, (0, 0.775, 0.006), (0.220, 0.008, 0.115))
    rod(m, metal, (-0.122, 0.779, 0.059), (0.122, 0.779, 0.059), 0.005, 0.005, 8)
    for sign in [-1, 1]:
        x = 0.274 * sign
        for z in [-0.052, 0.052]:
            rod(m, metal, (x, 0.561, z), (x + sign * 0.028, 0.561, z), 0.008, 0.008, 8)
        rod(
            m,
            metal,
            (x + sign * 0.025, 0.560, -0.052),
            (x + sign * 0.025, 0.560, 0.052),
            0.009,
            0.009,
            8,
        )
    m.box(badge, (0, 0.475, -0.272), (0.127, 0.077, 0.01))
    for width, y in [(0.086, 0.484), (0.061, 0.464)]:
        m.box(body, (0, y, -0.278), (width, 0.005, 0.002))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    for m in [tree(out), bin_model(out)]:
        m.write(out)


if __name__ == "__main__":
    main()
