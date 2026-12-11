"""Build six original vertex-coloured frontage plants from the standard library.

The shrub and underplant pairs share a soil-centred metre-scale pivot.
Run: py -3 tools/art_pipeline/build_frontage_plants.py --output assets/kits/models
"""

from argparse import ArgumentParser
from math import cos, hypot, pi, sin, sqrt, tau
from pathlib import Path
from random import Random

from build_court_props import ROOT, cross, subtract, unit
from build_works_receiving_skid import BinaryModel


GOLDEN = pi * (3.0 - sqrt(5.0))
UP = (0.0, 1.0, 0.0)
BOXWOOD = ((46, 70, 41), (70, 101, 52), (90, 118, 62), (108, 131, 73))
VIBURNUM = ((48, 71, 37), (67, 96, 49), (88, 115, 57), (108, 132, 73))
SHADE = ((48, 78, 55), (65, 103, 69), (88, 124, 76), (113, 143, 85))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b, strict=True))


def shift(a, b, scale):
    return tuple(x + y * scale for x, y in zip(a, b, strict=True))


def tone(rgb, factor):
    return tuple(min(255, round(x * factor)) for x in rgb)


def linear_byte(srgb):
    value = srgb / 255.0
    linear = value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4
    return round(linear * 255.0)


class Plant:
    def __init__(self):
        self.points, self.normals, self.colours, self.faces = [], [], [], []

    def part(self, points, normals, colours, faces):
        base = len(self.points)
        self.points.extend(points)
        self.normals.extend(normals)
        self.colours.extend((*map(linear_byte, rgb), 255) for rgb in colours)
        for a, b, c in faces:
            lhs = subtract(points[b], points[a])
            rhs = subtract(points[c], points[a])
            facing = tuple(x + y + z for x, y, z in zip(normals[a], normals[b], normals[c], strict=True))
            if dot(cross(lhs, rhs), facing) < 0.0:
                b, c = c, b
            self.faces.append((base + a, base + b, base + c))

    def write(self, path, scale):
        data = BinaryModel()
        points = [tuple(c * f for c, f in zip(p, scale, strict=True)) for p in self.points]
        normals = [unit(tuple(c / f for c, f in zip(n, scale, strict=True))) for n in self.normals]
        color = data.accessor(self.colours, "VEC4", "B", 5121, 34962)
        data.accessors[color]["normalized"] = True
        primitive = {
            "attributes": {
                "POSITION": data.accessor(points, "VEC3", "f", 5126, 34962, bounds=True),
                "NORMAL": data.accessor(normals, "VEC3", "f", 5126, 34962),
                "COLOR_0": color,
            },
            "indices": data.accessor([(i,) for face in self.faces for i in face], "SCALAR", "H", 5123, 34963),
            "material": 0,
        }
        scene = {
            "asset": {"version": "2.0", "generator": "Survival Lab original frontage plants"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": path.stem, "mesh": 0}],
            "meshes": [{"name": path.stem, "primitives": [primitive]}],
            "materials": [{"name": "Matte woody branches and foliage", "doubleSided": True,
                          "pbrMetallicRoughness": {"metallicFactor": 0.0, "roughnessFactor": 0.78}}],
            "accessors": data.accessors,
            "bufferViews": data.views,
        }
        data.write(path, scene)
        bounds = [max(abs(p[axis]) for p in points) for axis in range(3)]
        radius = max(hypot(p[0], p[2]) for p in points)
        print(f"{path.name}  {len(self.faces):4} triangles  extents {bounds!r}  radius {radius:.4f} m")


def lobe(plant, rng, center, radii, palette, near):
    sides, rows = (10, 5) if near else (7, 3)
    points, normals, colours, faces = [], [], [], []
    for row in range(1, rows):
        pitch = pi * row / rows
        for col in range(sides):
            angle = tau * (col + 0.23 * (row % 2)) / sides
            radial = rng.uniform(0.85, 1.00)
            direction = (sin(pitch) * cos(angle), cos(pitch), sin(pitch) * sin(angle))
            scaled = tuple(n * r for n, r in zip(direction, radii, strict=True))
            points.append(shift(center, scaled, radial))
            normals.append(unit(direction))
            tone_index = 1 if row <= rows * 0.5 else 0
            colours.append(tone(palette[tone_index], rng.uniform(0.82, 1.05)))
    for row in range(rows - 2):
        for col in range(sides):
            a = row * sides + col
            b = row * sides + (col + 1) % sides
            faces.extend(((a, b, a + sides), (b, b + sides, a + sides)))
    top, bottom = len(points), len(points) + 1
    points.extend((shift(center, UP, radii[1]), shift(center, UP, -radii[1])))
    normals.extend((UP, (0.0, -1.0, 0.0)))
    colours.extend((palette[1], palette[0]))
    last = (rows - 2) * sides
    for col in range(sides):
        next_col = (col + 1) % sides
        faces.extend(((top, col, next_col), (bottom, last + col, last + next_col)))
    plant.part(points, normals, colours, faces)


def branch(plant, base, top, radius, palette):
    axis = unit(subtract(top, base))
    across = unit(cross(axis, (0.0, 0.0, 1.0)))
    depth = cross(axis, across)
    normals = [shift(shift((0.0, 0.0, 0.0), across, cos(tau * i / 5)), depth, sin(tau * i / 5))
               for i in range(5)]
    lower = [shift(base, normal, radius) for normal in normals]
    lower = [(x, max(0.0, y), z) for x, y, z in lower]
    upper = [shift(top, normal, radius * 0.42) for normal in normals]
    faces = []
    for i in range(5):
        following = (i + 1) % 5
        faces.extend(((i, following, i + 5), (following, following + 5, i + 5)))
    plant.part(lower + upper, normals + normals, [palette[0]] * 5 + [palette[1]] * 5, faces)


def blade(plant, base, angle, length, width, rise, fall, roll, rgb, segments):
    forward = (cos(angle), 0.0, sin(angle))
    across = (sin(angle) * cos(roll), sin(roll), -cos(angle) * cos(roll))
    points, normals, colours, faces = [base], [UP], [tone(rgb, 0.80)], []
    for index in range(1, segments):
        s = index / segments
        spine = shift(shift(base, forward, s * length), UP, rise * sin(pi * s) + fall * s)
        spread = width * sin(pi * s) ** 0.82
        tangent = shift(forward, UP, (pi * rise * cos(pi * s) + fall) / length)
        true_normal = unit(cross(tangent, across))
        points.extend((shift(spine, across, -spread), shift(spine, UP, 0.19 * spread), shift(spine, across, spread)))
        normals.extend((unit(shift(true_normal, across, -0.20)), true_normal,
                        unit(shift(true_normal, across, 0.20))))
        colours.extend((tone(rgb, 0.91), tone(rgb, 1.07), tone(rgb, 0.97)))
    tip = shift(shift(base, forward, length), UP, fall)
    points.append(tip)
    normals.append(normals[-2])
    colours.append(tone(rgb, 1.03))
    faces.extend(((0, 1, 2), (0, 2, 3)))
    for row in range(segments - 2):
        for col in (0, 1):
            a = 1 + row * 3 + col
            faces.extend(((a, a + 1, a + 3), (a + 1, a + 4, a + 3)))
    end = len(points) - 1
    faces.extend(((end - 3, end - 2, end), (end - 2, end - 1, end)))
    plant.part(points, normals, colours, faces)


CLIPPED_LOBES = (
    ((-0.17, 0.32, 0.00), (0.245, 0.18, 0.262)),
    ((0.14, 0.318, 0.00), (0.252, 0.187, 0.272)),
    ((-0.04, 0.373, -0.110), (0.256, 0.13, 0.172)),
    ((0.08, 0.366, 0.101), (0.258, 0.124, 0.187)),
    ((-0.19, 0.411, 0.07), (0.185, 0.096, 0.168)),
    ((0.20, 0.397, -0.066), (0.182, 0.115, 0.190)),
)
ROUND_LOBES = (
    ((-0.19, 0.33, -0.035), (0.205, 0.155, 0.220)),
    ((0.16, 0.299, 0.030), (0.200, 0.148, 0.227)),
    ((-0.04, 0.37, -0.100), (0.169, 0.132, 0.175)),
    ((0.028, 0.392, 0.07), (0.173, 0.122, 0.158)),
    ((0.153, 0.408, -0.079), (0.156, 0.108, 0.148)),
)


def shrub(near, rounded):
    plant = Plant()
    palette = VIBURNUM if rounded else BOXWOOD
    lobes = ROUND_LOBES if rounded else CLIPPED_LOBES
    for i, (center, radii) in enumerate(lobes):
        rng = Random(199681 + i * 119)
        root = (0.014 * (i - 3), 0.0, 0.013 * (i % 3 - 1))
        joint = (center[0] * 0.66, center[1] * 0.64, center[2] * 0.58)
        bark = ((78, 72, 48), (111, 96, 62))
        branch(plant, root, joint, 0.011, bark)
        branch(plant, joint, center, 0.008, bark)
        lobe(plant, Random(199919 + 29 * i), center, radii, palette, near)
        # The same leaf anchors survive between detail levels in their signed crown.
        for j in range(28):
            angle = GOLDEN * j + GOLDEN * i + rng.uniform(-0.31, 0.31)
            h = rng.uniform(-0.47, 0.94)
            radial = sqrt(1.0 - h * h)
            root = (center[0] + radii[0] * 0.76 * cos(angle) * radial,
                    center[1] + radii[1] * 0.79 * h,
                    center[2] + radii[2] * 0.76 * sin(angle) * radial)
            direction = angle + rng.uniform(-0.50, 0.50)
            length = rng.uniform(0.091, 0.151) if rounded else rng.uniform(0.072, 0.119)
            width = length * rng.uniform(0.20, 0.31)
            fall = rng.uniform(-0.043, 0.030)
            roll = rng.uniform(-0.72, 0.72)
            lift = rng.uniform(0.006, 0.021)
            rgb = tone(palette[1 + rng.randrange(3)], rng.uniform(0.90, 1.06))
            if near or j % 4 == 0:
                blade(plant, root, direction, length, width, lift, fall, roll, rgb, 3 if near else 2)
        if rounded and i in (0, 2, 4):
            # Small cream flower heads leave the leaf mass dominant.
            for j in range(6):
                angle = j * GOLDEN + i
                origin = (center[0] + 0.073 * cos(angle), center[1] + radii[1] * 0.92 + 0.009 * sin(j),
                          center[2] + 0.056 * sin(angle))
                color = ((164, 166, 122), (209, 204, 169), (227, 215, 186))[j % 3]
                if near or j % 2 == 0:
                    blade(plant, origin, angle, 0.047, 0.022, 0.010, -0.009, 0.10, color, 2)
    return plant


def shade(near):
    plant = Plant()
    rng = Random(199372)
    for i in range(37):
        angle = i * GOLDEN + rng.uniform(-0.14, 0.14)
        spread = rng.uniform(0.011, 0.034)
        root = (cos(angle) * spread, 0.008 + 0.004 * (i % 3), sin(angle) * spread)
        outward = rng.uniform(0.13, 0.24)
        width = rng.uniform(0.014, 0.033)
        rise = rng.uniform(0.099, 0.207)
        tip = rng.uniform(0.021, 0.091)
        roll = rng.uniform(-0.47, 0.47)
        color = tone(SHADE[i % 4], rng.uniform(0.93, 1.06))
        if near or i % 2 == 0:
            blade(plant, root, angle, outward, width, rise, tip, roll, color, 6 if near else 3)
    branch(plant, (0.0, 0.0, 0.0), (0.008, 0.054, 0.004), 0.024, ((56, 79, 49), (80, 104, 58)))
    return plant


def build(output):
    output.mkdir(parents=True, exist_ok=True)
    pairs = {
        "clipped": ((shrub(True, False), shrub(False, False)), (0.460, 0.566, 0.346)),
        "round": ((shrub(True, True), shrub(False, True)), (0.432, 0.558, 0.326)),
        "shade": ((shade(True), shade(False)), (0.255, 0.272, 0.255)),
    }
    for name, (models, target) in pairs.items():
        positions = models[0].points + models[1].points
        measure = tuple(max(abs(p[i]) for p in positions) for i in range(3))
        if name == "shade":
            radius = max(hypot(p[0], p[2]) for p in positions)
            measure = (radius, measure[1], radius)
        scale = tuple(limit / actual for limit, actual in zip(target, measure, strict=True))
        for plant, level in zip(models, ("near", "mid"), strict=True):
            assert all(p[1] >= 0.0 for p in plant.points)
            assert (700 <= len(plant.faces) <= 2400) if level == "near" else (len(plant.faces) <= 600)
            plant.write(output / f"frontage-plants-{name}-{level}.glb", scale)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    build(parser.parse_args().output)
