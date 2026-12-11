"""Original compact guest bathroom fixtures. All dimensions fit their marked floor square."""

from itertools import pairwise
from math import cos, pi, sin

from build_court_props import Model
from build_focal_furniture import perimeter
from build_parlor_seating import circle_part


def basin(m, mat, rows, offset=0):
    # Solid elliptical lip runs from the underside up and round into a recessed bowl.
    rings = [
        [
            (rx * cos(2 * pi * j / 32), y, z + rz * sin(2 * pi * j / 32) + offset)
            for j in range(32)
        ]
        for y, rx, rz, z in rows
    ]
    for a, b in pairwise(rings):
        for j in range(32):
            k = (j + 1) % 32
            m.quad(mat, [a[j], b[j], b[k], a[k]])
    ring = rings[-1]
    y, _, _, z = rows[-1]
    for j in range(0, 32, 2):
        m.quad(mat, [(0, y, z + offset), ring[(j + 2) % 32], ring[j + 1], ring[j]])


def faucet(m, chrome, dark, z, y):
    circle_part(
        m,
        chrome,
        (0, y, z),
        [(0, 0.03, 0.03), (0.078, 0.024, 0.024), (0.115, 0.015, 0.015)],
        16,
    )
    m.box(chrome, (0, y + 0.108, z - 0.058), (0.034, 0.032, 0.15))
    m.box(chrome, (0, y + 0.09, z - 0.125), (0.033, 0.042, 0.034))
    for sign in (-1, 1):
        x = 0.109 * sign
        circle_part(
            m,
            chrome,
            (x, y, z),
            [(0, 0.033, 0.033), (0.018, 0.029, 0.029), (0.045, 0.016, 0.016)],
            12,
        )
        m.box(chrome, (x, y + 0.048, z), (0.086, 0.014, 0.026))
        m.box(dark, (x, y + 0.057, z), (0.014, 0.006, 0.014))


def bathroom(folder, kind):
    m = Model("guest-" + kind, folder)
    ceramic = m.material("Warm vitreous china", (0.80, 0.85, 0.79), 0.23)
    enamel = m.material("Porcelain enamel", (0.76, 0.85, 0.84), 0.24)
    chrome = m.material("Polished chrome", (0.62, 0.71, 0.71), 0.19, 0.83)
    steel = m.material("Dark trim and drain", (0.12, 0.15, 0.15), 0.38, 0.56)
    if kind == "sink":
        circle_part(
            m,
            ceramic,
            (0, 0, 0.113),
            [
                (0, 0.142, 0.130),
                (0.055, 0.176, 0.132),
                (0.11, 0.103, 0.100),
                (0.58, 0.085, 0.087),
                (0.711, 0.134, 0.105),
            ],
            24,
        )
        basin(
            m,
            ceramic,
            [
                (0.635, 0.12, 0.105, 0.10),
                (0.72, 0.30, 0.20, 0.045),
                (0.795, 0.367, 0.263, 0.040),
                (0.816, 0.362, 0.251, 0.040),
                (0.812, 0.295, 0.202, 0.015),
                (0.733, 0.198, 0.137, 0.015),
                (0.701, 0.041, 0.041, 0.042),
            ],
        )
        circle_part(
            m, chrome, (0, 0.701, 0.042), [(0, 0.03, 0.03), (0.004, 0.03, 0.03)], 16
        )
        m.box(ceramic, (0, 0.788, 0.242), (0.54, 0.047, 0.123))
        faucet(m, chrome, steel, 0.235, 0.811)
        # The soap and washcloth shelf is part of the washstand, clear of the taps.
        for x in (-0.25, 0.25):
            m.box(chrome, (x, 0.963, 0.328), (0.025, 0.340, 0.035))
        m.box(ceramic, (0, 1.145, 0.292), (0.624, 0.036, 0.190))
    elif kind == "toilet":
        circle_part(
            m,
            ceramic,
            (0, 0, 0),
            [
                (0, 0.177, 0.215),
                (0.048, 0.195, 0.226),
                (0.12, 0.141, 0.176),
                (0.26, 0.130, 0.165),
                (0.35, 0.19, 0.235),
            ],
            24,
        )
        basin(
            m,
            ceramic,
            [
                (0.26, 0.15, 0.19, -0.054),
                (0.34, 0.219, 0.262, -0.06),
                (0.421, 0.244, 0.306, -0.06),
                (0.438, 0.236, 0.296, -0.06),
                (0.433, 0.163, 0.222, -0.060),
                (0.357, 0.063, 0.086, -0.06),
            ],
        )
        circle_part(
            m,
            enamel,
            (0, 0.44, -0.065),
            [(0, 0.229, 0.282), (0.021, 0.232, 0.282), (0.028, 0.218, 0.269)],
            32,
        )
        m.box(ceramic, (0, 0.56, 0.242), (0.445, 0.412, 0.226))
        m.box(enamel, (0, 0.778, 0.248), (0.472, 0.038, 0.252))
        m.box(chrome, (-0.161, 0.711, 0.113), (0.111, 0.021, 0.028))
        m.box(steel, (0.122, 0.449, 0.14), (0.089, 0.023, 0.048))
    elif kind == "tub":
        # A square-ended compact seat bath. Rolled rim, interior seat, and fitted plumbing.
        shell = [
            (0.038, 0.356, 0.403),
            (0.082, 0.403, 0.444),
            (0.47, 0.442, 0.463),
            (0.497, 0.441, 0.466),
            (0.501, 0.356, 0.377),
            (0.44, 0.334, 0.355),
            (0.158, 0.279, 0.295),
            (0.143, 0.252, 0.260),
        ]
        rings = [
            [(x, y, z) for x, z in perimeter(w * 2, d * 2, 0.115)] for y, w, d in shell
        ]
        for a, b in pairwise(rings):
            for j in range(len(a)):
                k = (j + 1) % len(a)
                m.quad(enamel, [a[j], b[j], b[k], a[k]])
        m.box(enamel, (0, 0.13, 0), (0.51, 0.028, 0.55))
        m.box(enamel, (0, 0.229, 0.244), (0.454, 0.166, 0.212))
        circle_part(
            m, steel, (0, 0.145, -0.172), [(0, 0.029, 0.029), (0.004, 0.029, 0.029)], 12
        )
        faucet(m, chrome, steel, 0.391, 0.496)
    elif kind == "shower":
        m.box(enamel, (0, 0.044, 0.037), (0.847, 0.088, 0.844))
        for x in [-0.408, 0.408]:
            m.box(ceramic, (x, 0.108, 0.037), (0.031, 0.064, 0.844))
        for z in [-0.374, 0.448]:
            m.box(ceramic, (0, 0.108, z), (0.847, 0.064, 0.032))
        circle_part(
            m, steel, (0, 0.09, 0.074), [(0, 0.047, 0.047), (0.004, 0.047, 0.047)], 16
        )
        for x in (-0.335, 0.335):
            m.box(chrome, (x, 1.078, 0.392), (0.025, 1.933, 0.025))
        # One frosted narrow panel; the open side is the actual approach.
        glass = m.material("Reeded shower glass", (0.52, 0.69, 0.66), 0.35, 0.08)
        m.materials[glass]["alphaMode"] = "BLEND"
        m.materials[glass]["pbrMetallicRoughness"]["baseColorFactor"][3] = 0.26
        m.box(glass, (0.333, 1.075, 0.115), (0.012, 1.81, 0.529))
        for y in (0.164, 1.984):
            m.box(chrome, (0.335, y, 0.116), (0.027, 0.024, 0.55))
        m.box(chrome, (0, 1.51, 0.404), (0.027, 0.97, 0.031))
        m.box(chrome, (0, 1.985, 0.304), (0.025, 0.028, 0.23))
        circle_part(
            m,
            chrome,
            (0, 1.909, 0.192),
            [(0, 0.073, 0.062), (0.024, 0.076, 0.065), (0.067, 0.029, 0.027)],
            20,
        )
        m.box(chrome, (0, 1.034, 0.381), (0.18, 0.082, 0.055))
    return m
