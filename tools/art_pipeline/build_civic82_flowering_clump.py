"""Build an original ground-centred coneflower clump in metres, with +Y up.

Run with Python 3 and Pillow. The plant geometry and its embedded colour atlas
are both generated here.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, hypot, pi, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT, cross, unit


ASSET = "civic82-flowering-clump"
TILE = 64
GUTTER = 5
GOLDEN_ANGLE = 2.39996
COLOURS = (
    ("leaf", (72, 107, 64), (105, 134, 77)),
    ("leaf", (52, 87, 59), (81, 119, 78)),
    ("stem", (72, 99, 57), (120, 134, 75)),
    ("cone", (102, 65, 45), (179, 121, 62)),
    ("ray", (147, 77, 105), (226, 150, 170)),
    ("ray", (160, 96, 120), (228, 174, 184)),
    ("ray", (170, 118, 112), (243, 219, 195)),
    ("ray", (126, 65, 98), (205, 132, 158)),
)


def write_atlas(folder):
    rng = Random(82147)
    image = Image.new("RGB", (4 * TILE, 2 * TILE))
    pixels = image.load()
    extent = TILE - 2 * GUTTER - 1
    for index, (kind, base, tip) in enumerate(COLOURS):
        for y in range(TILE):
            along = 1 - min(1, max(0, (y - GUTTER) / extent))
            for x in range(TILE):
                side = min(1, max(0, (x - GUTTER) / extent))
                mid = abs(2 * side - 1)
                grain = rng.uniform(-2.1, 2.1)
                blend = along
                if kind == "leaf":
                    blend = 0.36 + 0.32 * along
                    grain += 19 * max(0, 1 - mid * 12)
                    grain += 2.2 * cos(tau * (5.5 * along - 0.6 * mid))
                    grain -= 9 * mid**2
                elif kind == "ray":
                    blend = 0.22 + 0.78 * along**0.61
                    grain += (1.0 + 1.8 * along) * cos(tau * (side * 4 + along * 0.11))
                    grain -= 4 * mid**2
                elif kind == "cone":
                    blend = 0.43 + 0.45 * along
                    grain += 10 * sin(tau * (4 * side + 0.22 * cos(tau * along * 3)))
                    grain += rng.uniform(-9, 9)
                else:
                    blend = 0.27 + along * 0.3
                    grain += 4 * cos(side * tau)
                pixels[(index % 4) * TILE + x, (index // 4) * TILE + y] = tuple(
                    round(max(0, min(255, a + (b - a) * blend + grain)))
                    for a, b in zip(base, tip, strict=True)
                )
    image.save(folder / "coneflower-colour.jpg", quality=94, subsampling=0)


def uv(tile, left=0, top=0, right=1, bottom=1):
    x = (tile % 4) * TILE + GUTTER + 0.5
    y = (tile // 4) * TILE + GUTTER + 0.5
    span = TILE - 2 * GUTTER - 1
    return (
        (x + left * span) / (4 * TILE),
        (y + top * span) / (2 * TILE),
        (x + right * span) / (4 * TILE),
        (y + bottom * span) / (2 * TILE),
    )


def frame(y_axis):
    x_axis = unit(cross(y_axis, (0, 0, 1)))
    return x_axis, y_axis, cross(x_axis, y_axis)


def place(origin, axes, x, y, z):
    right, up, away = axes
    return tuple(origin[i] + x * right[i] + y * up[i] + z * away[i] for i in range(3))


def blade(model, material, tile, origin, axes, angle, keys):
    """A folded blade with gaps between silhouettes and an exposed midrib."""
    c, s = cos(angle), sin(angle)
    rows = []
    for length, height, half_width, fold, twist in keys:
        rows.append(
            [
                place(
                    origin, axes,
                    length * c - span * s, height + rise, length * s + span * c,
                )
                for span, rise in ((-half_width, -twist), (0, fold), (half_width, twist))
            ]
        )
    segments = len(rows) - 1
    for i, (back, front) in enumerate(pairwise(rows)):
        for half in (0, 1):
            texture = uv(
                tile, half / 2, 1 - (i + 1) / segments,
                (half + 1) / 2, 1 - i / segments,
            )
            model.quad(
                material,
                [back[half], back[half + 1], front[half + 1], front[half]],
                texture,
            )


def leaf(model, material, rng, origin, angle, reach, width, rise, tile):
    roll = rng.uniform(-0.26, 0.26) * width
    keys = (
        (0, 0, 0.0018, 0, 0),
        (reach * 0.28, rise * 0.54, width * 0.79, width * 0.15, roll * 0.22),
        (reach * 0.60, rise, width, width * 0.22, roll),
        (reach * 0.82, rise * 1.10 - reach * 0.12, width * 0.58, width * 0.10, roll * 0.65),
        (reach, rise * 0.91 - reach * 0.24, 0.0012, 0, 0),
    )
    blade(model, material, tile, origin, frame((0, 1, 0)), angle, keys)


def ring(origin, axes, offset, radius, sides):
    return [
        place(origin, axes, radius * cos(tau * i / sides), offset, radius * sin(tau * i / sides))
        for i in range(sides)
    ]


def pipe(model, material, tile, rings):
    sides = len(rings[0])
    layers = len(rings) - 1
    for layer, (lower, upper) in enumerate(pairwise(rings)):
        for i in range(sides):
            j = (i + 1) % sides
            texture = uv(
                tile, i / sides, 1 - (layer + 1) / layers,
                (i + 1) / sides, 1 - layer / layers,
            )
            model.quad(material, [lower[i], upper[i], upper[j], lower[j]], texture)


def bloom(model, material, rng, center, tilt, size, colour, rays):
    axes = frame(unit((tilt[0], 1, tilt[1])))
    for i in range(rays):
        angle = tau * i / rays + rng.uniform(-0.087, 0.087)
        reach = size * rng.uniform(0.83, 1.13)
        width = reach * rng.uniform(0.135, 0.202)
        drop = rng.uniform(0.29, 0.47) * reach
        roll = width * rng.uniform(-0.44, 0.44)
        colour_id = 5 if colour == 4 and i % 5 == 0 else colour
        keys = (
            (size * 0.21, 0, width * 0.39, 0, 0),
            (reach * 0.49, 0.004, width * 0.78, width * 0.16, roll),
            (reach * 0.79, -drop * 0.43, width, width * 0.19, roll * 0.7),
            (reach, -drop, width * 0.34, 0, roll * 0.21),
        )
        blade(model, material, colour_id, center, axes, angle, keys)

    sides = 8
    profile = ((-0.08, 0.18), (0, 0.33), (0.20, 0.28), (0.36, 0.14))
    rings = [ring(center, axes, y * size, r * size, sides) for y, r in profile]
    pipe(model, material, 3, rings)
    if not rays:
        sepal = ring(center, axes, -0.15 * size, 0.16 * size, sides)
        pipe(model, material, 1, [sepal, rings[1]])
    crown = place(center, axes, 0, size * 0.389, 0)
    tip = rings[-1]
    for i in range(0, sides, 2):
        model.quad(material, [tip[i], crown, tip[(i + 2) % sides], tip[i + 1]], uv(3))


def clump(folder):
    model = Model(ASSET, folder)
    material = model.material(
        "Coneflower rays, seed heads and leaves", (1, 1, 1),
        0.83, base="coneflower-colour.jpg",
    )
    model.materials[material]["doubleSided"] = True
    rng = Random(82051)
    # Uneven heads leave recognizable flower silhouettes when seen from above.
    heads = (
        ((-0.04, 0.889, 0.014), (-0.10, -0.14), 0.122, 4, 10),
        ((0.245, 0.742, 0.064), (0.22, 0.06), 0.129, 6, 9),
        ((0.115, 0.832, -0.196), (0.07, -0.20), 0.105, 7, 10),
        ((-0.161, 0.720, -0.213), (-0.19, -0.19), 0.110, 5, 9),
        ((-0.278, 0.647, 0.027), (-0.30, 0.06), 0.117, 4, 8),
        ((-0.146, 0.793, 0.205), (-0.18, 0.24), 0.124, 6, 9),
        ((0.147, 0.645, 0.245), (0.12, 0.25), 0.106, 5, 9),
        ((0.271, 0.830, -0.116), (0.23, -0.16), 0.071, 4, 0),
    )
    up = frame((0, 1, 0))
    for i, (head, tilt, size, colour, rays) in enumerate(heads):
        x, y, z = head
        phase = i * GOLDEN_ANGLE
        start = (0.061 * cos(phase), 0, 0.054 * sin(phase))
        middle = (x * 0.46 + start[0], y * 0.48, z * 0.53 + start[2])
        neck = (x * 0.86, y * 0.78, z * 0.88)
        stem = ((start, 0.011), (middle, 0.0085), (neck, 0.0055), (head, 0.0042))
        pipe(model, material, 2, [ring(p, up, 0, radius, 5) for p, radius in stem])
        leaf(
            model, material, rng, middle, phase,
            rng.uniform(0.19, 0.26), 0.041, 0.113, i % 2,
        )
        leaf(
            model, material, rng, neck, phase + pi,
            rng.uniform(0.12, 0.18), 0.028, 0.065, (i + 1) % 2,
        )
        bloom(model, material, rng, head, tilt, size, colour, rays)

    for i in range(12):
        phase = i * GOLDEN_ANGLE + 0.3
        start = (0.046 * cos(phase), rng.uniform(0.012, 0.17), 0.042 * sin(phase))
        leaf(
            model, material, rng, start, phase, rng.uniform(0.21, 0.367),
            rng.uniform(0.037, 0.056), rng.uniform(0.12, 0.27), i % 2,
        )

    triangle_count = 2 * sum(map(len, model.faces.values()))
    points = [vertex[0] for face in model.faces[material] for vertex in face]
    low, high = min(p[1] for p in points), max(p[1] for p in points)
    radius = max(hypot(p[0], p[2]) for p in points)
    if low != 0 or high > 1 or radius > 0.50 or triangle_count > 2000:
        raise ValueError(
            f"Plant exceeds the civic budget ({low=:.3f}, {high=:.3f}, "
            f"{radius=:.3f}, {triangle_count=})"
        )
    print(f"Ground {low:.3f} m, height {high:.3f} m, canopy radius {radius:.3f} m")
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="civic82-flower-") as temporary:
        folder = Path(temporary)
        write_atlas(folder)
        clump(folder).write(args.output)


if __name__ == "__main__":
    main()
