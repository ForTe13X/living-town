"""Thrown forms and independently painted glaze recipes, in real metres."""

from itertools import pairwise
from math import cos, pi, sin
from random import Random

from build_court_props import Model
from build_gallery_fittings import rod
from PIL import Image, ImageDraw


def glaze_maps(folder):
    rng = Random(63371)
    for name, sky, pool, line in [
        ("celadon", (137, 183, 169), (83, 142, 136), (187, 213, 187)),
        ("ochre", (206, 151, 83), (147, 92, 51), (230, 187, 121)),
        ("indigo", (88, 119, 148), (54, 78, 112), (172, 182, 183)),
    ]:
        im = Image.new("RGB", (256, 192))
        pix = im.load()
        for y in range(192):
            for x in range(256):
                u, v = 2 * pi * x / 256, y / 191
                flow = 0.5 + 0.5 * cos(5 * u + v * 0.8) * sin(2 * u - v * 2)
                tint = 0.14 + 0.4 * flow + 0.17 * v
                noise = rng.uniform(-3, 3)
                pix[x, y] = tuple(
                    round((1 - tint) * a + tint * b + noise) for a, b in zip(sky, pool)
                )
        d = ImageDraw.Draw(im)
        for _ in range(390):
            x, y = rng.randrange(256), rng.randrange(192)
            d.point((x, y), fill=pool if rng.randrange(4) else line)
        im.save(folder / f"{name}.jpg", quality=94)


def lathe(m, mat, rings, sides=36, at=(0, 0, 0), *, cylindrical_uv=False):
    """Closed wall sections may turn back into the cavity; the hollow rim and inner surface remain real."""
    h = max(y for y, r in rings) - min(y for y, r in rings)
    low = min(y for y, r in rings)

    def point(row, i):
        y, r = row
        t = 2 * pi * i / sides
        return at[0] + r * cos(t), at[1] + y, at[2] + r * sin(t)

    for a, b in pairwise(rings):
        for i in range(sides):
            corners = [point(a, i), point(b, i), point(b, i + 1), point(a, i + 1)]
            va, vb = (a[0] - low) / max(h, 0.001), (b[0] - low) / max(h, 0.001)
            if cylindrical_uv:
                # Start with the circumferential edge so the brush band travels around the pot.
                corners = corners[1:] + corners[:1]
                va, vb = 1.0 - vb, 1.0 - va
            m.quad(mat, corners, (i / sides, vb, (i + 1) / sides, va))


def jug_handle(m, mat, body, belly, high, low):
    pts = [
        (body, high, 0),
        (body + belly * 0.47, high + belly * 0.20, 0),
        (body + belly * 0.93, high - belly * 0.05, 0),
        (body + belly, high - belly * 0.60, 0),
        (body + belly * 0.75, low + belly * 0.20, 0),
        (body, low, 0),
    ]
    for a, b in pairwise(pts):
        rod(m, mat, a, b, 0.010, 0.010, 12)


def vessel(folder, form, finish, *, cylindrical_glaze=False):
    m = Model(f"pottery-{form}-{finish}", folder)
    colour = (0.74, 0.44, 0.30) if finish == "green" else (1, 1, 1)
    surface = m.material(
        "Damp unglazed clay" if finish == "green" else "Pooled stoneware glaze",
        colour,
        0.44 if finish == "green" else 0.22,
        base=None if finish == "green" else finish + ".jpg",
    )
    foot = m.material("Wiped foot ring", (0.69, 0.47, 0.32), 0.76)
    slip = m.material(
        "Iron oxide brush band" if finish != "green" else "Wet thrown ridge",
        (0.29, 0.22, 0.16) if finish != "green" else (0.69, 0.43, 0.29),
        0.37,
    )
    if form == "plate":
        shape = [
            (0.005, 0.072),
            (0.012, 0.095),
            (0.030, 0.117),
            (0.038, 0.127),
            (0.041, 0.128),
            (0.043, 0.126),
            (0.037, 0.115),
            (0.021, 0.093),
            (0.017, 0.001),
        ]
        stripe = [(0.038, 0.121), (0.039, 0.122)]
    elif form == "bowl":
        shape = [
            (0.009, 0.053),
            (0.018, 0.070),
            (0.043, 0.096),
            (0.077, 0.112),
            (0.102, 0.119),
            (0.109, 0.119),
            (0.110, 0.113),
            (0.082, 0.105),
            (0.044, 0.085),
            (0.023, 0.057),
            (0.021, 0.001),
        ]
        stripe = [(0.081, 0.1142), (0.084, 0.1150)]
    elif form == "jug":
        shape = [
            (0.009, 0.061),
            (0.024, 0.077),
            (0.091, 0.096),
            (0.143, 0.091),
            (0.182, 0.068),
            (0.212, 0.052),
            (0.243, 0.061),
            (0.249, 0.065),
            (0.250, 0.058),
            (0.239, 0.054),
            (0.211, 0.044),
            (0.187, 0.059),
            (0.150, 0.080),
        ]
        stripe = [(0.139, 0.092), (0.145, 0.0913)]
        jug_handle(m, surface, 0.072, 0.060, 0.205, 0.094)
        for i in range(11):
            # Pulled lip on the side opposite the handle.
            t = pi - 0.62 + 1.24 * i / 11
            u = t + 1.24 / 11

            def lip(a, r, lift):
                w = max(0, 1 - abs(a - pi) / 0.62)
                return (
                    (r + 0.020 * w**2) * cos(a),
                    0.249 + lift * w**2,
                    (r + 0.020 * w**2) * sin(a),
                )

            m.quad(
                surface,
                [
                    lip(t, 0.058, 0),
                    lip(t, 0.067, 0.009),
                    lip(u, 0.067, 0.009),
                    lip(u, 0.058, 0),
                ],
            )
    else:
        shape = [
            (0.008, 0.050),
            (0.017, 0.059),
            (0.028, 0.067),
            (0.109, 0.075),
            (0.136, 0.073),
            (0.142, 0.074),
            (0.145, 0.069),
            (0.137, 0.066),
            (0.043, 0.058),
            (0.019, 0.046),
            (0.017, 0.001),
        ]
        stripe = [(0.105, 0.075), (0.110, 0.0755)]
        jug_handle(m, surface, 0.065, 0.047, 0.115, 0.045)
    r = shape[0][1]
    lathe(m, foot, [(0.001, r * 0.94), (0.004, r), (shape[0][0] + 0.001, r)])
    lathe(m, surface, shape, cylindrical_uv=cylindrical_glaze)
    lathe(m, slip, stripe)
    return m
