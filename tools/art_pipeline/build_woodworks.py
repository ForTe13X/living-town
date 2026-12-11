"""Build two guarded wood-processing machines, both planer lengths, and their feed stock.

Run with the standard library from any directory. The two CC0 photographs in
inputs/woodworks are cropped by the UVs and embedded in the workpiece glTFs.
Model coordinates are metres with the operator end at z=-0.5.
"""

from pathlib import Path
from math import sin, cos, pi
from build_court_props import Model, ROOT

INPUT = Path(__file__).parent / "inputs" / "woodworks"
OUTPUT = ROOT / "assets" / "kits" / "models"


def materials(m):
    return dict(
        cast=m.material("Painted cast iron", (0.075, 0.24, 0.205), 0.58, 0.38),
        guard=m.material("Ochre enamel guards", (0.72, 0.36, 0.075), 0.54, 0.20),
        iron=m.material("Graphite steel", (0.102, 0.128, 0.139), 0.65, 0.67),
        steel=m.material("Bright machined steel", (0.59, 0.64, 0.65), 0.34, 0.70),
        zinc=m.material("Galvanized duct", (0.45, 0.51, 0.53), 0.49, 0.58),
        dark=m.material("Belts, lens gaskets and gaps", (0.031, 0.048, 0.047), 0.87),
        ivory=m.material("Instrument face", (0.84, 0.84, 0.75), 0.63),
        red=m.material("Red stop button", (0.71, 0.088, 0.057), 0.54),
        blue=m.material(
            "Machine badge", (1.0, 1.0, 1.0), 0.66, base="instrument-plate.jpg"
        ),
    )


def turn(m, mat, center, axis, profile, sides=18):
    # The ring plane and its direction give an outward normal on each profile.
    a, b = (axis + 1) % 3, (axis + 2) % 3

    def vertex(row, i):
        height, radius = row
        angle = 2 * pi * i / sides
        pt = list(center)
        pt[axis] += height
        pt[a] += radius * cos(angle)
        pt[b] += radius * sin(angle)
        return tuple(pt)

    for lo, hi in zip(profile, profile[1:]):
        for i in range(sides):
            points = [
                vertex(lo, i),
                vertex(lo, i + 1),
                vertex(hi, i + 1),
                vertex(hi, i),
            ]
            if lo[1] == 0:
                points = points[2:] + points[:2]
            m.quad(mat, points, (i / sides, 0.0, (i + 1) / sides, 1.0))


def axle(m, mat, c, axis, length, radius, sides=16):
    turn(
        m,
        mat,
        c,
        axis,
        [
            (-length / 2, 0),
            (-length / 2, radius),
            (length / 2, radius),
            (length / 2, 0),
        ],
        sides,
    )


def profile_box(m, mat, xspan, profile):
    """Extrude a counterclockwise polygon in the y-z plane along X."""
    if (
        sum(y * w - v * z for (y, z), (v, w) in zip(profile, profile[1:] + profile[:1]))
        < 0
    ):
        profile = profile[::-1]
    x0, x1 = xspan
    yc = sum(y for y, z in profile) / len(profile)
    zc = sum(z for y, z in profile) / len(profile)
    for (y, z), (v, w) in zip(profile, profile[1:] + profile[:1]):
        m.quad(mat, [(x0, y, z), (x0, v, w), (x1, v, w), (x1, y, z)])
        m.quad(mat, [(x1, yc, zc), (x1, y, z), (x1, v, w), (x1, v, w)])
        m.quad(mat, [(x0, yc, zc), (x0, v, w), (x0, y, z), (x0, y, z)])


def plate(m, k, x, y, z):
    m.box(k["blue"], (x, y, z), (0.22, 0.135, 0.014))
    for dy, w in [(0.034, 0.16), (0.005, 0.12), (-0.030, 0.15)]:
        m.box(k["ivory"], (x, y + dy, z - 0.009), (w, 0.014, 0.008))


def wheel(m, k, c, r):
    turn(
        m,
        k["iron"],
        c,
        0,
        [
            (-0.039, r - 0.036),
            (-0.039, r),
            (0.039, r),
            (0.039, r - 0.036),
            (-0.039, r - 0.036),
        ],
        22,
    )
    for i in range(5):
        a = 2 * pi * i / 5
        y, z = c[1], c[2]
        dy, dz = cos(a), sin(a)
        p = [
            (y - 0.015 * dz, z + 0.015 * dy),
            (y + 0.015 * dz, z - 0.015 * dy),
            (y + dy * r + 0.015 * dz, z + dz * r - 0.015 * dy),
            (y + dy * r - 0.015 * dz, z + dz * r + 0.015 * dy),
        ]
        profile_box(m, k["steel"], (c[0] - 0.018, c[0] + 0.018), p)
    axle(m, k["zinc"], c, 0, 0.105, 0.064)


def rail_bed(m, k, end):
    for x in [-0.97, -0.14]:
        m.box(k["iron"], (x, 0.37, end * 0.5), (0.105, 0.38, end + 0.82))
        m.box(k["steel"], (x, 0.584, end * 0.5), (0.145, 0.05, end + 0.86))
    for z in [-0.22, 0.90, end - 0.85, end + 0.2]:
        m.box(k["cast"], (-0.55, 0.14, z), (1.48, 0.23, 0.19))
        for x in [-1.11, 0.07]:
            axle(m, k["zinc"], (x, 0.27, z), 1, 0.045, 0.041, 8)


def head_saw():
    m = Model("woodworks-head-saw", INPUT)
    k = materials(m)
    end = 4.0
    mid = 2.0
    rail_bed(m, k, end)
    # Welded bed and a band head with separately accessible upper wheel cover.
    m.box(k["iron"], (0.64, 0.16, mid), (1.33, 0.31, 1.48))
    profile_box(
        m,
        k["cast"],
        (0.14, 1.13),
        [
            (0.28, mid - 0.66),
            (1.97, mid - 0.49),
            (2.32, mid - 0.36),
            (2.33, mid + 0.39),
            (1.76, mid + 0.52),
            (0.28, mid + 0.68),
        ][::-1],
    )
    axle(m, k["iron"], (0.37, 1.01, mid), 0, 0.82, 0.44, 28)
    turn(
        m,
        k["guard"],
        (0.53, 2.36, mid),
        0,
        [
            (-0.55, 0),
            (-0.55, 0.55),
            (-0.50, 0.635),
            (0.42, 0.635),
            (0.47, 0.55),
            (0.47, 0),
        ],
        36,
    )
    turn(
        m,
        k["iron"],
        (1.008, 2.36, mid),
        0,
        [(0, 0.49), (0, 0.515), (0.010, 0.515), (0.010, 0.49), (0, 0.49)],
        36,
    )
    axle(m, k["zinc"], (1.024, 2.36, mid), 0, 0.041, 0.15, 22)
    for i in range(8):
        a = 2 * pi * i / 8
        axle(
            m,
            k["steel"],
            (1.024, 2.36 + 0.53 * cos(a), mid + 0.53 * sin(a)),
            0,
            0.025,
            0.025,
            6,
        )
    for x in [-0.06, 0.055]:
        m.box(k["steel"], (x, 1.55, mid - 0.55), (0.016, 0.51, 0.057))
    m.box(k["guard"], (0.038, 1.85, mid - 0.55), (0.28, 0.25, 0.26))
    wheel(m, k, (1.19, 1.53, mid - 0.21), 0.205)
    axle(m, k["iron"], (0.94, 0.65, mid + 0.66), 2, 0.72, 0.24, 20)
    for z in [mid + 0.32 + i * 0.082 for i in range(9)]:
        axle(m, k["cast"], (0.94, 0.65, z), 2, 0.034, 0.263, 20)
    m.box(k["dark"], (0.94, 0.645, mid + 1.045), (0.30, 0.30, 0.04))
    desk(m, k)
    plate(m, k, 0.60, 1.49, mid - 0.526)
    return m


def desk(m, k):
    m.box(k["iron"], (0.04, 0.49, -0.28), (0.13, 0.98, 0.13))
    m.box(k["guard"], (0.04, 0.98, -0.28), (0.61, 0.17, 0.32))
    for x, mat in [(-0.16, "red"), (-0.04, "cast"), (0.09, "ivory")]:
        axle(m, k[mat], (x, 1.089, -0.31), 1, 0.06, 0.04, 12)
    m.box(k["dark"], (0.22, 1.071, -0.23), (0.12, 0.012, 0.057))


def planer(depth):
    m = Model(f"woodworks-planer-{depth}", INPUT)
    k = materials(m)
    end = depth - 1.0
    mid = end * 0.5
    for x in [-0.71, 0.71]:
        m.box(k["cast"], (x, 0.40, mid), (0.24, 0.75, min(end + 0.65, 1.42)))
        m.box(k["iron"], (x, 0.064, mid), (0.42, 0.128, min(end + 0.82, 1.62)))
    m.box(k["dark"], (0.0, 0.53, mid), (1.54, 0.64, 0.86))
    for x in [-0.80, 0.80]:
        edge = [
            (0.43, mid - 0.54),
            (1.30, mid - 0.54),
            (1.51, mid - 0.37),
            (1.51, mid + 0.31),
            (1.30, mid + 0.54),
            (0.43, mid + 0.54),
        ][::-1]
        profile_box(m, k["cast"], (x - 0.135, x + 0.135), edge)
        for z in [mid - 0.37, mid + 0.37]:
            axle(m, k["steel"], (x, 1.04, z), 1, 0.72, 0.053)
            axle(m, k["iron"], (x, 1.37, z), 1, 0.095, 0.078, 8)
    # The feed throat remains open beneath a sloped chip hood and dust takeoff.
    hood = [
        (1.16, mid - 0.49),
        (1.35, mid - 0.49),
        (1.64, mid - 0.20),
        (1.68, mid + 0.17),
        (1.43, mid + 0.48),
        (1.16, mid + 0.48),
    ][::-1]
    profile_box(m, k["guard"], (-0.76, 0.76), hood)
    turn(
        m,
        k["zinc"],
        (0.20, 1.60, mid + 0.10),
        1,
        [
            (0, 0.30),
            (0.09, 0.30),
            (0.23, 0.15),
            (0.40, 0.15),
            (0.40, 0.12),
            (0.34, 0.12),
        ],
        25,
    )
    for z in [mid - 0.48, mid + 0.48]:
        axle(m, k["dark"], (0.0, 1.084, z), 0, 1.49, 0.077, 20)
    for n in range(depth * 3):
        z = -0.33 + n * (end + 0.66) / (depth * 3 - 1)
        axle(m, k["steel"], (0.0, 0.78, z), 0, 1.56, 0.070)
    for x in [-0.83, 0.83]:
        m.box(k["iron"], (x, 0.742, mid), (0.082, 0.16, end + 0.84))
    wheel(m, k, (1.008, 1.065, mid), 0.207)
    for i in range(6):
        m.box(k["iron"], (-0.942, 1.33 - i * 0.085, mid), (0.014, 0.019, 0.53))
    m.box(k["ivory"], (0.68, 1.33, mid - 0.553), (0.095, 0.39, 0.009))
    for i in range(7):
        m.box(
            k["dark"],
            (0.69, 1.18 + i * 0.051, mid - 0.56),
            (0.052 if i % 2 else 0.077, 0.008, 0.006),
        )
    plate(m, k, -0.22, 1.29, mid - 0.495)
    desk(m, k)
    return m


def timber_stock(log):
    m = Model("woodworks-saw-carriage" if log else "woodworks-planer-board", INPUT)
    endgrain = m.material(
        "Growth rings at cut faces", (1.0, 1.0, 1.0), 0.89, base="crosscut-rings.jpg"
    )
    if not log:
        grain = m.material(
            "Planed pine", (1.0, 0.94, 0.83), 0.78, base="wood_table.jpg"
        )
        # A 2 mm eased arris on each edge. Longitudinal UVs follow one board in the scan.
        cross = [
            (-0.208, -0.041),
            (0.208, -0.041),
            (0.21, -0.039),
            (0.21, 0.039),
            (0.208, 0.041),
            (-0.208, 0.041),
            (-0.21, 0.039),
            (-0.21, -0.039),
        ]
        for i, (x, y) in enumerate(cross):
            x1, y1 = cross[(i + 1) % len(cross)]
            m.quad(
                grain,
                [(x1, y1, -0.58), (x1, y1, 0.58), (x, y, 0.58), (x, y, -0.58)],
                (0.09, 0.27, 0.91, 0.35),
            )
            for z, back in [(0.58, False), (-0.58, True)]:
                p, q = (x, y, z), (x1, y1, z)
                if back:
                    p, q = q, p
                m.quad(endgrain, [(0.0, 0.0, z), p, q, q])
                uv = [
                    (0.50, 0.45),
                    (0.50 + p[0], 0.45 - p[1]),
                    (0.5 + q[0], 0.45 - q[1]),
                ]
                m.faces[endgrain][-1] = [
                    (pt, n, t, uv[min(k, 2)])
                    for k, (pt, n, t, _) in enumerate(m.faces[endgrain][-1])
                ]
        return m
    k = {
        "cast": m.material("Carriage enamel", (0.075, 0.24, 0.205), 0.58, 0.38),
        "iron": m.material("Clamp steel", (0.102, 0.128, 0.139), 0.65, 0.67),
    }
    bark = m.material("Rough bark", (0.77, 0.74, 0.69), 0.96, base="bark_brown_02.jpg")
    m.box(k["cast"], (0.0, -0.19, 0.0), (0.89, 0.17, 1.43))
    for x in [-0.417, 0.417]:
        for z in [-0.49, 0.49]:
            axle(m, k["iron"], (x, -0.305, z), 0, 0.09, 0.125)
        m.box(k["iron"], (x, 0.026, 0.0), (0.071, 0.29, 0.85))
    for z in [-0.53, 0.53]:
        m.box(k["iron"], (0.0, -0.055, z), (0.87, 0.14, 0.085))

    def ring(i, j):
        a = 2 * pi * i / 27
        radius = (0.226 - 0.016 * j) * (
            1.0 + 0.035 * sin(5 * a + 0.44) + 0.019 * cos(9 * a + j * 0.4)
        )
        return (radius * cos(a), 0.138 + radius * sin(a), -0.81 + j * 0.81)

    for j in range(2):
        for i in range(27):
            m.quad(
                bark,
                [ring(i, j), ring(i + 1, j), ring(i + 1, j + 1), ring(i, j + 1)],
                (i / 27, j * 0.5, (i + 1) / 27, (j + 1) * 0.5),
            )
    # The disk is parameterized in its own cross-section so the rings form one end grain.
    for j in [0, 2]:
        for i in range(27):
            angles = [2 * pi * i / 27, 2 * pi * (i + 1) / 27]
            first, second = ring(i, j), ring(i + 1, j)
            pts = [(0.0, 0.138, first[2]), first, second, second]
            uv = [
                (0.5, 0.5),
                (0.5 + 0.49 * cos(angles[0]), 0.5 - 0.49 * sin(angles[0])),
                (0.5 + 0.49 * cos(angles[1]), 0.5 - 0.49 * sin(angles[1])),
            ]
            if j == 0:
                pts = [pts[0], second, first, first]
                uv = [uv[0], uv[2], uv[1]]
            m.quad(endgrain, pts)
            m.faces[endgrain][-1] = [
                (p, n, t, uv[min(i, 2)])
                for i, (p, n, t, _) in enumerate(m.faces[endgrain][-1])
            ]
    return m


if __name__ == "__main__":
    for model in [
        head_saw(),
        planer(3),
        planer(2),
        timber_stock(True),
        timber_stock(False),
    ]:
        model.write(OUTPUT)
