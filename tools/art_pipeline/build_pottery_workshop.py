"""Build original wheel, kiln, storage, pressing and display equipment and thrown sale stock."""

import argparse
from itertools import pairwise
from pathlib import Path
from tempfile import TemporaryDirectory

from build_bank_fittings import veneers
from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part, rounded
from pottery_wares import glaze_maps, lathe, vessel


def materials(m):
    return {
        "wood": m.material(
            "Waxed maple, cross-grain edges",
            (0.95, 0.91, 0.80),
            0.60,
            base="quarter-cut.jpg",
        ),
        "enamel": m.material("Sage enamel", (0.31, 0.49, 0.43), 0.39, 0.19),
        "steel": m.material("Brushed steel", (0.55, 0.62, 0.62), 0.32, 0.64),
        "black": m.material("Motor housing and gasket", (0.096, 0.112, 0.110), 0.63),
        "chalk": m.material("Bisque and white slip", (0.79, 0.72, 0.57), 0.74),
        "iron": m.material("Blackened angle iron", (0.19, 0.22, 0.23), 0.46, 0.58),
        "brick": m.material("Porous firebrick", (0.74, 0.56, 0.39), 0.86),
        "red": m.material("Kiln oxide jacket", (0.43, 0.25, 0.19), 0.55, 0.30),
        "glaze": m.material("Ivory glaze", (0.76, 0.78, 0.69), 0.22),
    }


def model(f, name):
    m = Model("pottery-" + name, f)
    return m, materials(m)


def tube(m, mat, x, y, z, r, h):
    circle_part(m, mat, (x, y, z), [(0, r, r), (h, r, r)], 28)


def legs(m, mat, top, width, depth, foot=0.044):
    for x in (-width, width):
        for z in (-depth, depth):
            m.box(mat, (x, top / 2, z), (foot, top, foot))


def rack(f, kind):
    m, s = model(f, kind)
    steel = kind == "drying-rack"
    stand = s["iron" if steel else "wood"]
    shelf = s["wood"]
    island = kind == "island"
    elev = [0.213, 0.583, 0.953] if island else [0.213, 0.583, 0.953, 1.323]
    h = 0.95 if island else 1.65
    legs(m, stand, h, 0.435, 0.198, 0.043 if steel else 0.058)
    for y in elev:
        m.box(shelf, (0, y - 0.018, 0), (0.932, 0.036, 0.456))
        if steel:
            for z in (-0.210, 0.210):
                m.box(stand, (0, y - 0.053, z), (0.928, 0.047, 0.025))
        else:
            m.box(s["iron"], (0, y - 0.045, -0.210), (0.902, 0.016, 0.018))
            m.box(s["chalk"], (-0.255, y - 0.025, -0.232), (0.117, 0.026, 0.005))
    if steel:
        for a, b in [
            ((-0.417, 0.265, 0.216), (0.417, 1.59, 0.216)),
            ((0.417, 0.265, 0.22), (-0.417, 1.59, 0.22)),
        ]:
            rod(m, s["steel"], a, b, 0.009, 0.009, 6)
    else:
        m.box(s["wood"], (0, h - 0.031, 0.181), (0.980, 0.077, 0.051))
        m.box(s["wood"], (0, (h - 0.12) * 0.5 + 0.12, 0.204), (0.985, h - 0.12, 0.036))
        m.box(s["wood"], (0, 0.124, 0.014), (0.966, 0.166, 0.420))
        if not island:
            m.box(s["wood"], (0, h, 0.0), (0.993, 0.055, 0.485))
    return m


def wheel(f, simple):
    m, s = model(f, "kick-wheel" if simple else "power-wheel")
    legs(m, s["iron"], 0.61, 0.305, 0.258)
    if simple:
        tube(m, s["wood"], 0, 0.105, 0, 0.315, 0.061)
        tube(m, s["iron"], 0, 0.167, 0, 0.056, 0.435)
        for z in [-0.244, 0.244]:
            m.box(s["wood"], (0, 0.351, z), (0.636, 0.063, 0.061))
    else:
        rounded(m, s["enamel"], (0, 0.35, 0.058), (0.625, 0.526, 0.55), 0.062)
        for x in [-0.198, -0.100, 0, 0.100, 0.198]:
            m.box(s["black"], (x, 0.324, -0.219), (0.049, 0.159, 0.013))
        m.box(s["black"], (0.278, 0.115, -0.342), (0.128, 0.063, 0.172))
        for z in [-0.40, -0.37, -0.34, -0.31]:
            m.box(s["iron"], (0.278, 0.149, z), (0.122, 0.013, 0.009))
    tube(m, s["steel"], 0, 0.561, 0, 0.209, 0.087)
    # Integral stationary splash pan, with a visible recess around the removable bat.
    lathe(
        m,
        s["glaze"],
        [
            (0.606, 0.225),
            (0.615, 0.334),
            (0.656, 0.382),
            (0.718, 0.391),
            (0.725, 0.379),
            (0.668, 0.357),
            (0.626, 0.222),
        ],
    )
    return m


def wheel_frame(f, simple):
    m, s = model(f, "kick-seat" if simple else "power-seat")
    legs(m, s["wood" if simple else "iron"], 0.442, 0.211, 0.185)
    for z in [-0.170, 0.170]:
        m.box(s["wood"], (0, 0.275, z), (0.462, 0.047, 0.038))
    rounded(m, s["wood"], (0, 0.453, -0.04), (0.535, 0.065, 0.455), 0.028)
    # Tool well at the back edge of the integral work seat.
    for x in [-0.245, 0.245]:
        m.box(s["iron"], (x, 0.549, 0.219), (0.037, 0.282, 0.038))
    m.box(s["wood"], (0, 0.676, 0.257), (0.558, 0.041, 0.158))
    for x in [-0.197, -0.122, -0.066]:
        rod(
            m, s["black"], (x, 0.709, 0.227), (x + 0.037, 0.711, 0.291), 0.007, 0.005, 8
        )
    return m


def bat(f):
    m, s = model(f, "wheel-bat")
    tube(m, s["steel"], 0, 0, 0, 0.251, 0.032)
    tube(m, s["wood"], 0, 0.032, 0, 0.248, 0.021)
    for x in [-0.185, 0.185]:
        tube(m, s["iron"], x, 0.052, 0, 0.010, 0.004)
    for h, z in [(0, 0.125), (0.034, 0.165)]:
        m.box(s["chalk"], (-0.098, 0.054, z), (0.126 - h, 0.003, 0.009))
    return m


def wet(f):
    m = Model("pottery-throwing-clay", f)
    clay = m.material("Watered throwing clay", (0.61, 0.356, 0.235), 0.24)
    lathe(
        m,
        clay,
        [
            (0.001, 0.081),
            (0.018, 0.093),
            (0.053, 0.109),
            (0.084, 0.114),
            (0.157, 0.107),
            (0.169, 0.112),
            (0.175, 0.111),
            (0.177, 0.100),
            (0.161, 0.098),
            (0.056, 0.091),
            (0.035, 0.001),
        ],
    )
    for y in [0.061, 0.090, 0.120]:
        r = 0.113 - abs(y - 0.085) * 0.09
        lathe(m, clay, [(y, r), (y + 0.003, r + 0.001)])
    return m


def kiln(f, part):
    m, s = model(f, "kiln-" + part)
    if part == "chamber":
        for x in [-0.348, 0.348]:
            m.box(s["iron"], (x, 0.113, 0), (0.064, 0.226, 0.748))
            m.box(s["red"], (x, 0.842, 0.012), (0.172, 1.22, 0.785))
            m.box(s["iron"], (x, 1.418, 0.012), (0.174, 0.034, 0.794))
            for by in range(5):
                m.box(
                    s["brick"], (x, 0.420 + by * 0.190, -0.393), (0.125, 0.184, 0.048)
                )
        # Discrete sticks and the reusable igniter rest on this real fuel shelf.
        m.box(s["iron"], (0, 0.134, -0.199), (0.650, 0.038, 0.464))
        m.box(s["brick"], (0, 0.341, -0.009), (0.733, 0.216, 0.761))
        m.box(s["brick"], (0, 1.317, -0.009), (0.733, 0.193, 0.761))
        # An arched fireclay vault rises over the refractory box.
        lathe(
            m,
            s["red"],
            [
                (1.421, 0.394),
                (1.498, 0.389),
                (1.591, 0.346),
                (1.664, 0.278),
                (1.711, 0.173),
                (1.733, 0.016),
            ],
        )
        for i in range(11):
            from math import cos, pi, sin

            a = pi * i / 11 + 0.012
            b = pi * (i + 1) / 11 - 0.012

            def block(t, r, z):
                return (r * cos(t), 0.982 + r * sin(t), z)

            front = [
                block(a, 0.216, -0.451),
                block(a, 0.318, -0.451),
                block(b, 0.318, -0.451),
                block(b, 0.216, -0.451),
            ]
            back = [(x, y, -0.388) for x, y, _ in front]
            m.quad(s["brick"], list(reversed(front)))
            for j in range(4):
                m.quad(
                    s["brick"],
                    [front[j], back[j], back[(j + 1) % 4], front[(j + 1) % 4]],
                )
        m.box(s["brick"], (0, 0.851, 0.373), (0.678, 0.970, 0.060))
        for h in [0.534, 0.817]:
            m.box(s["chalk"], (0, h, 0.029), (0.531, 0.036, 0.531))
            for x in [-0.190, 0.190]:
                m.box(s["brick"], (x, h - 0.105, 0.100), (0.036, 0.186, 0.042))
        for y in [0.636, 1.08]:
            m.box(s["iron"], (-0.408, y, -0.414), (0.075, 0.154, 0.052))
    elif part == "door":
        m.box(s["red"], (0.348, 0.0, 0.0), (0.692, 0.941, 0.086))
        m.box(s["brick"], (0.348, 0.0, 0.054), (0.550, 0.792, 0.058))
        for y in [-0.351, 0.350]:
            m.box(s["iron"], (0.353, y, -0.050), (0.678, 0.037, 0.020))
        m.box(s["iron"], (0.638, -0.028, -0.079), (0.039, 0.211, 0.081))
        rod(
            m,
            s["steel"],
            (0.205, 0.205, -0.055),
            (0.205, 0.205, -0.076),
            0.041,
            0.037,
            16,
        )
        rod(
            m,
            s["black"],
            (0.205, 0.205, -0.077),
            (0.205, 0.205, -0.082),
            0.020,
            0.018,
            16,
        )
    elif part == "return":
        legs(m, s["iron"], 0.225, 0.336, 0.289)
        m.box(s["red"], (0, 0.828, 0), (0.751, 1.209, 0.732))
        for h in [0.323, 0.979, 1.419]:
            m.box(s["iron"], (0, h, 0), (0.759, 0.034, 0.743))
        tube(m, s["black"], 0.138, 1.427, 0.166, 0.092, 0.378)
        tube(m, s["steel"], 0.138, 1.716, 0.166, 0.101, 0.035)
        m.box(s["iron"], (-0.179, 1.142, -0.380), (0.295, 0.331, 0.075))
        m.box(s["chalk"], (-0.181, 1.200, -0.424), (0.196, 0.088, 0.020))
        m.box(s["black"], (-0.217, 1.198, -0.437), (0.065, 0.027, 0.008))
        rod(
            m,
            s["red"],
            (-0.171, 1.072, -0.421),
            (-0.171, 1.072, -0.455),
            0.037,
            0.033,
            16,
        )

    else:
        heat = m.material("Hot firebrick", (1, 0.25, 0.055), 0.89)
        m.materials[heat]["emissiveFactor"] = [1.0, 0.19, 0.025]
        for y in [0.480, 0.713, 0.974, 1.164]:
            m.box(heat, (0, y, 0.330), (0.508, 0.030, 0.019))
        # Small amber pilot belongs to a powered firing state only.
        m.box(heat, (-0.143, 1.045, -0.529), (0.047, 0.040, 0.005))
    return m


def bench(f, kind):
    m, s = model(f, kind)
    if kind in ("checkout", "checkout-end"):
        top = m.material(
            "Oiled chestnut work surface",
            (0.62, 0.46, 0.30),
            0.48,
            base="quarter-cut.jpg",
        )
        m.box(s["wood"], (0, 0.418, 0), (0.91, 0.801, 0.579))
        m.box(top, (0, 0.851, 0), (0.999, 0.069, 0.703))
        for x in [-0.28, 0, 0.28]:
            m.box(s["wood"], (x, 0.412, -0.300), (0.244, 0.574, 0.026))
        if kind == "checkout-end":
            return m
        # An open shop catalogue sits away from the finite transfer area.
        for i in [-1, 1]:
            m.box(s["black"], (-0.277 + i * 0.072, 0.892, 0.115), (0.146, 0.013, 0.162))
            m.box(s["chalk"], (-0.277 + i * 0.069, 0.902, 0.115), (0.136, 0.011, 0.151))
            for j in range(4):
                m.box(
                    s["iron"],
                    (-0.277 + i * 0.072, 0.909, 0.071 + j * 0.017),
                    (0.069, 0.003, 0.003),
                )
        return m
    legs(m, s["iron"], 0.800, 0.410, 0.245)
    for z in [-0.254, 0.254]:
        m.box(s["wood"], (0, 0.738, z), (0.926, 0.135, 0.061))
    m.box(s["wood"], (0, 0.312, 0.013), (0.867, 0.040, 0.442))
    m.box(s["wood"], (0, 0.830, 0), (0.996, 0.063, 0.640))
    if kind == "press":
        m.box(s["iron"], (0, 0.890, 0), (0.345, 0.055, 0.252))
        for x in [-0.148, 0.148]:
            m.box(s["enamel"], (x, 1.100, 0.073), (0.055, 0.432, 0.083))
        m.box(s["enamel"], (0, 1.305, 0.073), (0.360, 0.075, 0.095))
        tube(m, s["steel"], 0, 1.048, 0.062, 0.021, 0.342)
        m.box(s["iron"], (0, 1.055, 0.060), (0.190, 0.041, 0.138))
        rod(
            m,
            s["steel"],
            (-0.154, 1.336, 0.069),
            (0.193, 1.435, 0.069),
            0.014,
            0.014,
            10,
        )
        for x, y in [(-0.15, 1.336), (0.195, 1.435)]:
            tube(m, s["wood"], x, y - 0.015, 0.069, 0.022, 0.035)
    else:
        for i in range(4):
            rod(
                m,
                s["wood"],
                (-0.391 + 0.025 * i, 0.871, 0.119),
                (-0.268 + 0.022 * i, 0.875, 0.228),
                0.006,
                0.007,
                8,
            )
        m.box(s["chalk"], (0.303, 0.881, 0.165), (0.151, 0.038, 0.098))
    return m


def sink(f, basin):
    m, s = model(f, "sink" if basin else "wet-case")
    m.box(s["enamel"], (0, 0.427, 0.036), (0.933, 0.773, 0.542))
    for x in [-0.234, 0.234]:
        m.box(s["wood"], (x, 0.446, -0.246), (0.435, 0.625, 0.034))
        m.box(s["steel"], (x * 0.47, 0.665, -0.272), (0.065, 0.021, 0.024))
    if not basin:
        m.box(s["glaze"], (0, 0.858, 0.018), (0.995, 0.073, 0.655))
        return m
    for x in [-0.390, 0.390]:
        m.box(s["glaze"], (x, 0.868, 0.018), (0.213, 0.064, 0.655))
    for z in [-0.247, 0.275]:
        m.box(s["glaze"], (0, 0.868, z), (0.574, 0.064, 0.124))
    for x in [-0.272, 0.272]:
        m.box(s["steel"], (x, 0.832, 0), (0.035, 0.109, 0.406))
    m.box(s["steel"], (0, 0.787, 0), (0.556, 0.022, 0.419))
    tube(m, s["black"], 0.093, 0.800, 0.019, 0.027, 0.005)
    for a, b in pairwise(
        [
            (0, 0.901, 0.260),
            (0, 1.181, 0.260),
            (0, 1.197, 0.213),
            (0, 1.197, 0.050),
            (0, 1.152, 0.029),
        ]
    ):
        rod(m, s["steel"], a, b, 0.016, 0.017, 12)
    for x in [-0.112, 0.112]:
        tube(m, s["steel"], x, 0.900, 0.243, 0.025, 0.045)
        m.box(s["black"], (x, 0.948, 0.243), (0.069, 0.015, 0.019))
    return m


def sample_board(f):
    m, s = model(f, "glaze-board")
    m.box(s["wood"], (0, 1.677, 0.0), (0.860, 0.646, 0.036))
    m.box(s["chalk"], (0, 1.677, -0.024), (0.812, 0.596, 0.016))
    for i, shade in enumerate(
        [
            (0.26, 0.42, 0.39),
            (0.49, 0.37, 0.30),
            (0.25, 0.34, 0.49),
            (0.62, 0.56, 0.40),
            (0.43, 0.52, 0.51),
            (0.62, 0.36, 0.26),
        ]
    ):
        x = -0.240 + 0.238 * (i % 3)
        y = 1.797 - 0.227 * (i // 3)
        glaze = m.material("Fired clay test " + str(i), shade, 0.25)
        m.box(glaze, (x, y, -0.046), (0.158, 0.108, 0.022))
        m.box(s["wood"], (x, y - 0.078, -0.037), (0.127, 0.016, 0.009))
    return m


def ingredient(f, name):
    m, s = model(f, name)
    if name == "clay-block":
        clay = m.material("Fresh iron-bearing clay", (0.54, 0.32, 0.22), 0.63)
        rounded(m, clay, (0, 0.055, 0), (0.194, 0.11, 0.133), 0.018)
        for i in range(3):
            m.box(s["brick"], (-0.047 + i * 0.046, 0.110, 0.009), (0.008, 0.002, 0.108))
    elif name == "water-measure":
        lathe(
            m,
            s["steel"],
            [
                (0.003, 0.048),
                (0.013, 0.051),
                (0.117, 0.060),
                (0.122, 0.060),
                (0.123, 0.055),
                (0.014, 0.045),
            ],
        )
        water = m.material("Measured water", (0.39, 0.59, 0.62), 0.14)
        tube(m, water, 0, 0.087, 0, 0.055, 0.002)
        for a, b in pairwise(
            [(0.055, 0.102, 0), (0.088, 0.098, 0), (0.091, 0.047, 0), (0.052, 0.037, 0)]
        ):
            rod(m, s["steel"], a, b, 0.005, 0.005, 8)
    else:
        rounded(m, s["red"], (0, 0.024, 0), (0.119, 0.048, 0.057), 0.007)
        m.box(s["steel"], (0.066, 0.027, 0), (0.043, 0.041, 0.056))
        m.box(s["black"], (0.057, 0.054, 0), (0.030, 0.016, 0.038))
    return m


def detail(f, name):
    m, s = model(f, name)
    if name == "storage-jar":
        glaze = m.material("Salt-glazed ironstone", (0.58, 0.39, 0.25), 0.32)
        lathe(
            m,
            glaze,
            [
                (0.016, 0.173),
                (0.04, 0.199),
                (0.21, 0.234),
                (0.52, 0.251),
                (0.67, 0.212),
                (0.714, 0.152),
                (0.740, 0.154),
            ],
        )
        lathe(
            m,
            s["wood"],
            [(0.738, 0.155), (0.758, 0.166), (0.776, 0.144), (0.788, 0.026)],
        )
        tube(m, glaze, 0, 0.779, 0, 0.037, 0.034)
        for h, r in [(0.188, 0.232), (0.592, 0.235)]:
            lathe(m, s["brick"], [(h, r), (h + 0.012, r + 0.001)])
    elif name == "handbook":
        m.box(s["enamel"], (0, 0.026, 0), (0.149, 0.050, 0.205))
        m.box(s["chalk"], (0.005, 0.027, -0.002), (0.145, 0.039, 0.195))
        m.box(s["enamel"], (0, 0.052, 0), (0.150, 0.008, 0.205))
        m.box(s["chalk"], (0, 0.057, -0.048), (0.087, 0.003, 0.026))
        m.box(s["wood"], (0, 0.057, -0.016), (0.087, 0.003, 0.008))
    elif name in ("shop-window", "shop-jamb"):
        plaster = m.material("Soft plaster return", (0.74, 0.73, 0.62), 0.83)
        for x in (-0.476, 0.476):
            m.box(s["wood"], (x, 1.23, 0.506), (0.049, 2.46, 0.107))
        if name == "shop-window":
            # Ordinary sales opening measures .90 by 1.56 m from a .49 m sill.
            m.box(plaster, (0, 0.242, 0.511), (1.0, 0.484, 0.092))
            m.box(plaster, (0, 2.261, 0.511), (1.0, 0.404, 0.092))
            for y in (0.489, 2.054):
                m.box(s["wood"], (0, y, 0.480), (0.973, 0.052, 0.126))
            m.box(s["wood"], (0, 1.741, 0.499), (0.912, 0.025, 0.039))
            pane = m.material("Neutral glazing", (0.66, 0.77, 0.73), 0.14)
            m.materials[pane]["pbrMetallicRoughness"]["baseColorFactor"][3] = 0.13
            m.materials[pane]["alphaMode"] = "BLEND"
            m.materials[pane]["doubleSided"] = True
            m.quad(
                pane,
                [
                    (-0.45, 0.515, 0.513),
                    (-0.45, 2.025, 0.513),
                    (0.45, 2.025, 0.513),
                    (0.45, 0.515, 0.513),
                ],
            )
        else:
            m.box(plaster, (0, 2.284, 0.511), (1.0, 0.352, 0.092))
            m.box(s["wood"], (0, 2.100, 0.471), (0.970, 0.047, 0.103))
    else:
        workshop = name == "work-wall"
        base = m.material(
            "Warm limewashed masonry" if workshop else "Muted parchment plaster",
            (0.76, 0.74, 0.65) if workshop else (0.74, 0.73, 0.62),
            0.86,
        )
        m.box(base, (0, 1.23, 0.511), (1.0, 2.46, 0.092))
        if workshop:
            mortar = m.material("Lime mortar", (0.56, 0.55, 0.50), 0.90)
            for j in range(1, 10):
                y = 0.251 * j
                m.box(mortar, (0, y, 0.463), (1.0, 0.009, 0.006))
                for x in [-0.25, 0.25] if j % 2 else [0]:
                    m.box(mortar, (x, y - 0.125, 0.463), (0.008, 0.238, 0.006))
        else:
            m.box(s["wood"], (0, 0.087, 0.452), (1.0, 0.165, 0.054))
            m.box(s["wood"], (0, 2.435, 0.447), (1.0, 0.059, 0.076))
    return m


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--models", type=Path, default=ROOT / "assets/kits/models")
    args = p.parse_args()
    args.models.mkdir(exist_ok=True, parents=True)
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        veneers(root)
        glaze_maps(root)
        bodies = [wheel(root, s) for s in (True, False)] + [
            wheel_frame(root, s) for s in (True, False)
        ]
        bodies += [bat(root), wet(root), sample_board(root)]
        bodies += [kiln(root, part) for part in ("chamber", "door", "return", "heat")]
        bodies += [
            rack(root, kind) for kind in ("drying-rack", "retail-case", "island")
        ]
        bodies += [
            bench(root, k) for k in ("slab-bench", "press", "checkout", "checkout-end")
        ]
        bodies += [
            detail(root, k)
            for k in (
                "storage-jar",
                "handbook",
                "work-wall",
                "shop-wall",
                "shop-window",
                "shop-jamb",
            )
        ]
        bodies += [sink(root, b) for b in (True, False)]
        for form in ["mug", "bowl", "jug", "plate"]:
            bodies.extend(
                vessel(root, form, finish) for finish in ["celadon", "ochre", "indigo"]
            )
        bodies.append(vessel(root, "mug", "green"))
        bodies += [
            ingredient(root, name)
            for name in ("clay-block", "water-measure", "igniter")
        ]
        for m in bodies:
            m.write(args.models)


if __name__ == "__main__":
    main()
