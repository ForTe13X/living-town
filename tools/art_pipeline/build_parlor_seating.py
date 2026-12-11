"""Build original metre-scale parlor furniture and woven rug. Requires Pillow; no game files."""

import argparse
from copy import deepcopy
from itertools import pairwise
from math import cos, exp, hypot, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model, cross, subtract, unit
from parlor_textiles import textures


def circle_part(m, mat, center, rings, n=20):
    # Vertical turned section; the cross product for faces points away from its centre.
    def point(section, i):
        y, rx, rz = section
        t = 2 * pi * i / n
        return center[0] + rx * cos(t), center[1] + y, center[2] + rz * sin(t)

    for lo, hi in pairwise(rings):
        for i in range(n):
            m.quad(
                mat, [point(lo, i), point(hi, i), point(hi, i + 1), point(lo, i + 1)]
            )
    for h, up in [(rings[0], False), (rings[-1], True)]:
        hub = (center[0], center[1] + h[0], center[2])
        for i in range(0, n, 2):
            edge = [point(h, i + j) for j in range(3)]
            m.quad(mat, [hub, *reversed(edge)] if up else [hub, *edge])


def rounded(m, mat, center, size, radius, tilt=0.0, tuft=False):
    # A rounded cuboid with continuous normals and face-spanning UVs. Cushion crown and tuft
    # recesses affect both real silhouette and grazing highlights at the normal isometric zoom.
    half = [v / 2 for v in size]
    r = min(radius, min(half) * 0.90)

    faces = [
        ((0, 0, -1), (-1, 0, 0), (0, 1, 0)),
        ((0, 0, 1), (1, 0, 0), (0, 1, 0)),
        ((1, 0, 0), (0, 0, -1), (0, 1, 0)),
        ((-1, 0, 0), (0, 0, 1), (0, 1, 0)),
        ((0, 1, 0), (1, 0, 0), (0, 0, -1)),
        ((0, -1, 0), (1, 0, 0), (0, 0, 1)),
    ]

    def rotated(p):
        return (
            p[0],
            p[1] * cos(tilt) - p[2] * sin(tilt),
            p[1] * sin(tilt) + p[2] * cos(tilt),
        )

    for norm, right, up in faces:

        def at(u, v, norm=norm, right=right, up=up):
            p = [(a + b * u + c * v) * h for a, b, c, h in zip(norm, right, up, half)]
            inside = [max(-h + r, min(h - r, c)) for c, h in zip(p, half)]
            outward = unit(subtract(p, inside))
            vtx = [i + d * r for i, d in zip(inside, outward)]
            crown = (1 - abs(u) ** 3) * (1 - abs(v) ** 3)
            if norm[1] > 0:
                vtx[1] += 0.013 * crown
            if norm[2] < 0 and tuft:
                # Staggered button wells draw the surface in at each stitch. The folds flatten
                # before the edge so front and sides share their actual boundary.
                x, y = vtx[:2]
                spacing = size[0] / max(2, round(size[0] / 0.24))
                weight = 0.0
                for row, y0 in enumerate([-0.132, 0, 0.132]):
                    center_x = (
                        round(x / spacing - 0.5 * (row % 2)) + 0.5 * (row % 2)
                    ) * spacing
                    dx = (x - center_x) / 0.066
                    dy = (y - y0) / 0.042
                    weight += exp(-dx * dx - dy * dy)
                vtx[2] += (0.034 * weight - 0.014) * crown
            q = rotated(vtx)
            return tuple(c + v for c, v in zip(center, q))

        def grid(axis, norm=norm):
            axis_len = sum(abs(a) * h * 2 for a, h in zip(axis, half))
            edge = min(0.37, r * 2 / axis_len)
            steps = 8 if axis_len > 0.35 else 3
            if tuft and norm[2] < 0:
                steps = max(5, round(axis_len / 0.034))
            return sorted(
                {
                    -1.0,
                    1.0,
                    -1 + 0.27 * edge,
                    1 - 0.27 * edge,
                    -1 + 0.68 * edge,
                    1 - 0.68 * edge,
                    *[-1 + edge + (2 - 2 * edge) * i / steps for i in range(steps + 1)],
                }
            )

        us, vs = grid(right), grid(up)
        vertices = {}
        for u in us:
            for v in vs:
                p = at(u, v)
                tu = subtract(at(min(1, u + 0.0002), v), at(max(-1, u - 0.0002), v))
                tv = subtract(at(u, min(1, v + 0.0002)), at(u, max(-1, v - 0.0002)))
                vertices[u, v] = (
                    p,
                    unit(cross(tu, tv)),
                    (*unit(tu), -1.0),
                    ((u + 1) / 2, (1 - v) / 2),
                )
        for u, a in pairwise(us):
            for v, b in pairwise(vs):
                m.faces[mat].append(
                    [vertices[u, v], vertices[a, v], vertices[a, b], vertices[u, b]]
                )


def cord(m, mat, center, wide, deep, y, r=0.045):
    # True welt follows the rounded perimeter along each cushion edge.
    outline = []
    for ox, oz, start in [
        (wide / 2 - r, deep / 2 - r, 0),
        (-wide / 2 + r, deep / 2 - r, 90),
        (-wide / 2 + r, -deep / 2 + r, 180),
        (wide / 2 - r, -deep / 2 + r, 270),
    ]:
        for j in range(5):
            a = pi * (start + 90 * j / 4) / 180
            outline.append((center + ox + r * cos(a), y, oz + r * sin(a)))
    rings = []
    for i, p in enumerate(outline):
        back, fwd = outline[i - 1], outline[(i + 1) % len(outline)]
        dx, dz = fwd[0] - back[0], fwd[2] - back[2]
        n = hypot(dx, dz)
        rings.append(
            [
                (
                    p[0] + 0.0055 * dz / n * cos(j * pi / 3),
                    p[1] + 0.0055 * sin(j * pi / 3),
                    p[2] - 0.0055 * dx / n * cos(j * pi / 3),
                )
                for j in range(6)
            ]
        )
    for i, line in enumerate(rings):
        nxt = rings[(i + 1) % len(rings)]
        for j in range(6):
            k = (j + 1) % 6
            m.quad(mat, [line[j], line[k], nxt[k], nxt[j]])


def seat(folder, cloth, double):
    material_name = "chenille" if cloth else "hide"
    m = Model("parlor-" + material_name + ("-sofa" if double else "-chair"), folder)
    skin = m.material(
        "Dobby woven chenille" if cloth else "Rubbed cognac hide",
        (1.0, 1.0, 1.0),
        0.94 if cloth else 0.52,
        base=material_name + ".jpg",
    )
    seam = m.material(
        "Cushion welt", (0.152, 0.187, 0.134) if cloth else (0.145, 0.042, 0.016), 0.70
    )
    wood = m.material("Polished beech", (0.205, 0.105, 0.049), 0.48)
    stud = m.material("Antiqued nailhead", (0.45, 0.282, 0.114), 0.39, 0.50)
    w = 1.89 if double else 0.91
    for x in (-w / 2 + 0.107, w / 2 - 0.107):
        for z in (-0.297, 0.286):
            circle_part(
                m,
                wood,
                (x, 0, z),
                [
                    (0, 0.038, 0.039),
                    (0.039, 0.043, 0.042),
                    (0.082, 0.061, 0.061),
                    (0.116, 0.061, 0.061),
                ],
                10,
            )
    rounded(m, skin, (0, 0.205, -0.002), (w - 0.045, 0.237, 0.757), 0.043)
    # A restrained exposed wood toe-rail, recessed below the fabric apron.
    m.box(wood, (0, 0.114, -0.003), (w - 0.098, 0.037, 0.714))
    b = 0.127 if cloth else 0.150
    for side in (-1, 1):
        x = side * (w / 2 - b / 2 - 0.011)
        rounded(m, skin, (x, 0.428, 0.002), (b, 0.402, 0.739), 0.050)
        rounded(m, skin, (x, 0.617, 0.008), (b + 0.020, 0.163, 0.796), 0.074)
        if not cloth:
            for y in (0.30, 0.39, 0.48, 0.567):
                m.box(stud, (x, y, -0.370), (0.015, 0.015, 0.011))
    if not cloth:
        # The outside of the padded back is upholstered down to its supporting frame.
        rounded(m, skin, (0, 0.416, 0.300), (w - 0.080, 0.348, 0.148), 0.040)
        rounded(
            m,
            skin,
            (0, 0.650, 0.265),
            (w - 0.080, 0.476, 0.198),
            0.078,
            0.105,
            tuft=True,
        )
        for row, y in enumerate([-0.132, 0, 0.132]):
            span = w - 0.080
            pitch = span / max(2, round(span / 0.24))
            for i in range(-5, 6):
                x = (i + 0.5 * (row % 2)) * pitch
                if abs(x) > span / 2 - 0.070:
                    continue
                # Dark covered buttons sit in front of the pulled-in leather.
                m.box(seam, (x, 0.650 + y, 0.178 + 0.105 * y), (0.025, 0.023, 0.012))
    else:
        rounded(m, skin, (0, 0.595, 0.306), (w - 0.025, 0.557, 0.183), 0.076, 0.10)
    count = 2 if double else 1
    inner = w - 2 * b - 0.023
    for i in range(count):
        x = (i + 0.5 - count / 2) * inner / count
        width = inner / count - 0.014
        rounded(m, skin, (x, 0.373, -0.054), (width, 0.14, 0.645), 0.040)
        # The cord's z origin includes the seat's fore-aft placement.
        before = len(m.faces[seam])
        cord(m, seam, x, width - 0.018, 0.637, 0.407)
        for face in m.faces[seam][before:]:
            for j, (p, n, t, uv) in enumerate(face):
                face[j] = ((p[0], p[1], p[2] - 0.054), n, t, uv)
        if cloth:
            rounded(
                m, skin, (x, 0.647, 0.245), (width + 0.014, 0.431, 0.180), 0.076, 0.153
            )
    return m


def cabinet(folder):
    m = Model("parlor-side-cabinet", folder)
    walnut = m.material(
        "Quarter cut walnut", (0.90, 0.86, 0.81), 0.48, base="walnut.jpg"
    )
    edge = m.material("Oiled lip", (0.35, 0.158, 0.069), 0.47)
    dark = m.material("Drawer shadow", (0.052, 0.035, 0.024), 0.79)
    brass = m.material("Brushed brass", (0.58, 0.37, 0.135), 0.32, 0.65)
    for x in (-0.29, 0.29):
        for z in (-0.217, 0.217):
            circle_part(
                m,
                edge,
                (x, 0, z),
                [(0, 0.036, 0.036), (0.054, 0.045, 0.045), (0.106, 0.049, 0.049)],
                10,
            )
    m.box(dark, (0, 0.388, 0), (0.694, 0.57, 0.486))
    for x in (-0.34, 0.34):
        m.box(walnut, (x, 0.39, 0), (0.035, 0.58, 0.526))
    m.box(walnut, (0, 0.123, 0), (0.719, 0.076, 0.535))
    m.box(edge, (0, 0.670, 0), (0.76, 0.041, 0.568))
    m.box(walnut, (0, 0.701, 0), (0.791, 0.038, 0.598))
    for h in (0.255, 0.425, 0.587):
        m.box(walnut, (0, h, -0.256), (0.634, 0.153, 0.050))
        for dx in (-0.052, 0.052):
            m.box(brass, (dx, h + 0.005, -0.295), (0.025, 0.035, 0.026))
        m.box(brass, (0, h - 0.009, -0.312), (0.115, 0.019, 0.018))
    return m


def lamp(folder):
    m = Model("parlor-reading-lamp", folder)
    brass = m.material("Burnished brass", (0.52, 0.328, 0.127), 0.36, 0.57)
    stone = m.material("Bottle-green glaze", (0.106, 0.209, 0.159), 0.33)
    milk = m.material("Pleated warm linen", (0.95, 0.814, 0.541), 0.89)
    milk_hi = m.material("Linen facet", (0.99, 0.875, 0.639), 0.89)
    for shade in (milk, milk_hi):
        m.materials[shade]["emissiveFactor"] = [0.15, 0.112, 0.056]

    circle_part(
        m,
        brass,
        (0, 0, 0),
        [(0, 0.079, 0.079), (0.014, 0.083, 0.083), (0.031, 0.067, 0.067)],
        16,
    )
    circle_part(
        m,
        stone,
        (0, 0.031, 0),
        [
            (0, 0.058, 0.058),
            (0.054, 0.078, 0.078),
            (0.092, 0.070, 0.070),
            (0.151, 0.034, 0.034),
            (0.172, 0.029, 0.029),
        ],
        16,
    )
    circle_part(
        m,
        brass,
        (0, 0.200, 0),
        [
            (0, 0.026, 0.026),
            (0.019, 0.036, 0.036),
            (0.031, 0.017, 0.017),
            (0.123, 0.015, 0.015),
        ],
        16,
    )
    for i in range(32):

        def p(j, y, r):
            t = j * 2 * pi / 32
            r *= 1 if j % 2 == 0 else 0.945
            return (r * cos(t), y, r * sin(t))

        m.quad(
            milk if i % 2 == 0 else milk_hi,
            [
                p(i, 0.264, 0.147),
                p(i, 0.455, 0.077),
                p(i + 1, 0.455, 0.077),
                p(i + 1, 0.264, 0.147),
            ],
        )
    for y, r in [(0.260, 0.144), (0.453, 0.077)]:
        circle_part(m, milk, (0, y, 0), [(0, r, r), (0.009, r, r)], 32)
    circle_part(m, brass, (0, 0.457, 0), [(0, 0.017, 0.017), (0.024, 0.011, 0.011)], 12)
    return m


def rug(folder):
    m = Model("parlor-hearth-rug", folder)
    field = m.material(
        "Indigo floral flatweave", (1.0, 1.0, 1.0), 0.99, base="hearth-rug.jpg"
    )
    yarn = m.material("Unbleached fringe", (0.56, 0.44, 0.29), 0.99)
    m.quad(
        field,
        [
            (-0.5, 0.010, 0.47),
            (0.5, 0.010, 0.47),
            (0.5, 0.010, -0.47),
            (-0.5, 0.010, -0.47),
        ],
    )
    for s in (-1, 1):
        for n in range(47):
            x = (n - 23) * 0.0209
            m.box(yarn, (x, 0.006, s * 0.481), (0.011, 0.005, 0.028 + (n % 3) * 0.003))
    return m


def second_cloth_finish(doc):
    """Two complete scene choices share the same mesh accessors and woven texture."""
    sage = doc["materials"][0]
    sage["name"] = "Sage dobby chenille"
    slate = deepcopy(sage)
    slate["name"] = "Slate blue dobby chenille"
    sage["pbrMetallicRoughness"]["baseColorFactor"] = [0.71, 0.78, 0.60, 1.0]
    slate["pbrMetallicRoughness"]["baseColorFactor"] = [0.51, 0.63, 0.94, 1.0]
    slate_index = len(doc["materials"])
    doc["materials"].append(slate)
    other = deepcopy(doc["meshes"][0])
    other["name"] += " / slate blue"
    for primitive in other["primitives"]:
        if primitive["material"] == 0:
            primitive["material"] = slate_index
    doc["meshes"].append(other)
    doc["nodes"].append({"name": other["name"], "mesh": 1})
    doc["scenes"].append({"name": "Slate blue upholstery", "nodes": [1]})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temp:
        folder = Path(temp)
        textures(folder)
        for cloth in (False, True):
            for double in (False, True):
                seat(folder, cloth, double).write(
                    out, configure_scene=second_cloth_finish if cloth else None
                )
        for build in (cabinet, lamp, rug):
            build(folder).write(out)


if __name__ == "__main__":
    main()
