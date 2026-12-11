"""Build two original metre-scale street vehicles. Local +Z points toward the grille."""

from collections import defaultdict
from math import cos, sin, pi, sqrt
from pathlib import Path
import json
import struct
import zlib
from random import Random

OUT = Path(__file__).resolve().parents[2] / "assets/kits/models"


def sub(a, b):
    return tuple(i - j for i, j in zip(a, b))


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def dot(a, b):
    return sum(i * j for i, j in zip(a, b))


def unit(v):
    n = sqrt(dot(v, v))
    return tuple(i / n for i in v) if n else (0.0, 1.0, 0.0)


def paint_atlas():
    """Seamless low-contrast enamel grain, with road spray near the wheel arches."""
    size = 256
    rng = Random(0x5A17)
    rows = bytearray()
    for y in range(size):
        rows.append(0)
        height = (y + 0.5) / size * 2.15
        for x in range(size):
            z = (x + 0.5) / size * 5 - 2.5
            arch = max(0, 1 - min(abs(z + 1.42), abs(z - 1.39)) / 0.68)
            exposure = max(0, 1 - height / 0.94)
            noise = rng.random()
            spray = exposure * (0.43 + 0.57 * arch)
            fleck = spray * (20 + 60 * rng.random()) if noise < spray * 0.40 else 0
            value = round(
                250 - 14 * spray - fleck + 2.2 * noise + 1.4 * sin(17 * z + height * 3)
            )
            rows.extend(
                (
                    value,
                    max(0, value - round(spray * 2)),
                    max(0, value - round(spray * 5)),
                )
            )

    def chunk(kind, payload):
        return (
            struct.pack(">I", len(payload))
            + kind
            + payload
            + struct.pack(">I", zlib.crc32(kind + payload))
        )

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">2I5B", size, size, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


class Model:
    def __init__(self):
        self.faces = defaultdict(list)

    def face(self, mat, pts, outward):
        for i in range(1, len(pts) - 1):
            a, b, c = pts[0], pts[i], pts[i + 1]
            normal = cross(sub(b, a), sub(c, a))
            if dot(normal, normal) < 1e-18:
                continue
            n = unit(normal)
            if dot(n, outward) < 0:
                b, c = c, b
                n = tuple(-x for x in n)
            self.faces[mat].extend((p, n) for p in (a, b, c))

    def box(self, mat, center, size):
        x, y, z = center
        w, h, d = (a * 0.5 for a in size)
        for axis in range(3):
            u, v = (axis + 1) % 3, (axis + 2) % 3
            for sg in [-1, 1]:
                normal = [0, 0, 0]
                normal[axis] = sg
                pts = []
                for i, j in [(-1, -1), (1, -1), (1, 1), (-1, 1)]:
                    signs = [0, 0, 0]
                    signs[axis] = sg
                    signs[u] = i
                    signs[v] = j
                    pts.append(
                        tuple(c + s * t for c, s, t in zip((x, y, z), signs, (w, h, d)))
                    )
                self.face(mat, pts, normal)

    def loft(self, mat, rings):
        # Each ring is (z, half width, rocker, waist, slope at the shoulder).
        sections = []
        for z, w, low, high, crown in rings:
            sections.append(
                [
                    (-w * 0.9, low, z),
                    (-w, low + 0.075, z),
                    (-w, high - 0.09, z),
                    (-w * 0.94, high, z),
                    (-w * 0.70, high + crown, z),
                    (w * 0.70, high + crown, z),
                    (w * 0.94, high, z),
                    (w, high - 0.09, z),
                    (w, low + 0.075, z),
                    (w * 0.9, low, z),
                ]
            )
        for a, b in zip(sections, sections[1:]):
            for i in range(len(a)):
                j = (i + 1) % len(a)
                pts = (a[i], a[j], b[j], b[i])
                self.face(
                    mat, pts, ((a[i][0] + a[j][0]) / 2, 1 if 2 <= i <= 6 else -0.35, 0)
                )
        self.face(mat, sections[0], (0, 0, -1))
        self.face(mat, sections[-1], (0, 0, 1))

    def wheel(self, side, z, w, r):
        y = r
        layers = [
            (0.0, r * 0.83),
            (0.035, r * 0.945),
            (0.076, r),
            (0.185, r),
            (0.222, r * 0.91),
            (0.225, r * 0.62),
        ]
        axis = side * (w - 0.20)

        def point(x, radius, a):
            return (axis + side * x, y + radius * cos(a), z + radius * sin(a))

        for (x0, r0), (x1, r1) in zip(layers, layers[1:]):
            for k in range(32):
                a, b = 2 * pi * k / 32, 2 * pi * (k + 1) / 32
                self.face(
                    "rubber",
                    (
                        point(x0, r0, a),
                        point(x0, r0, b),
                        point(x1, r1, b),
                        point(x1, r1, a),
                    ),
                    (side * 0.3, cos((a + b) / 2), sin((a + b) / 2)),
                )
        for k in range(32):
            a, b = 2 * pi * k / 32, 2 * pi * (k + 1) / 32
            for x, r0, r1, mat in [
                (0.226, 0.63, 0.54, "alloy"),
                (0.228, 0.54, 0.50, "shadow"),
                (0.23, 0.50, 0.25, "steel"),
                (0.238, 0.25, 0.0, "alloy"),
            ]:
                self.face(
                    mat,
                    (
                        point(x, r * r0, a),
                        point(x, r * r0, b),
                        point(x, r * r1, b),
                        point(x, r * r1, a),
                    ),
                    (side, 0, 0),
                )
        for k in range(8):
            a = k * pi / 4
            self.face(
                "shadow",
                [
                    point(0.232, r * rad, angle)
                    for rad, angle in [
                        (0.31, a - 0.11),
                        (0.46, a - 0.13),
                        (0.46, a + 0.15),
                        (0.31, a + 0.09),
                    ]
                ],
                (side, 0, 0),
            )

    def glass(self, p, normal):
        self.face("seal", p, normal)
        mid = tuple(sum(q[i] for q in p) / 4 for i in range(3))

        def at(q, f, raise_by):
            return tuple(
                mid[i] + (q[i] - mid[i]) * f + normal[i] * raise_by for i in range(3)
            )

        inner = [at(q, 0.93, 0.008) for q in p]
        self.face("glass", inner, normal)
        a, b, c, d = inner
        # A narrow reflected sky band follows the upper edge of each sloping pane.
        lower = [
            tuple(
                0.58 * t + 0.42 * s + normal[i] * 0.002
                for i, (s, t) in enumerate(zip(bot, top))
            )
            for bot, top in [(a, d), (b, c)]
        ]
        self.face("sky", [*lower, at(c, 0.995, 0.005), at(d, 0.995, 0.005)], normal)

    def write(self, name):
        colors = {
            "seal": ([0.020, 0.023, 0.025], 0, 0.72),
            "rubber": ([0.025, 0.026, 0.029], 0, 0.90),
            "shadow": ([0.014, 0.017, 0.019], 0.05, 0.74),
            "alloy": ([0.62, 0.65, 0.65], 0.49, 0.38),
            "steel": ([0.26, 0.29, 0.30], 0.45, 0.57),
            "glass": ([0.16, 0.255, 0.365], 0.15, 0.26),
            "sky": ([0.24, 0.335, 0.445], 0.15, 0.30),
            "red": ([0.62, 0.041, 0.022], 0.10, 0.29),
            "amber": ([0.92, 0.39, 0.068], 0.10, 0.33),
            "lamp": ([0.82, 0.83, 0.70], 0.12, 0.25),
            "ivory": ([0.75, 0.72, 0.61], 0.06, 0.53),
            "check": ([0.076, 0.095, 0.076], 0.09, 0.58),
            "body": ([0.18, 0.29, 0.38], 0.4, 0.39),
            "livery": ([0.74, 0.72, 0.56], 0.1, 0.5),
        }
        shades = (
            [
                [0.16, 0.26, 0.37],
                [0.38, 0.16, 0.12],
                [0.43, 0.45, 0.40],
                [0.18, 0.33, 0.20],
            ]
            if name != "cargo-van"
            else [
                [0.62, 0.60, 0.52],
                [0.19, 0.30, 0.32],
                [0.43, 0.29, 0.16],
                [0.36, 0.39, 0.42],
            ]
        )
        shades.extend([[0.036, 0.041, 0.044], [0.52, 0.56, 0.58]])
        data = bytearray()
        views = []
        acc = []
        materials = []
        mat_ids = {}
        prims = []

        def accessor(values, bounds=False):
            ofs = len(data)
            dimensions = len(values[0])
            for v in values:
                data.extend(struct.pack(f"<{dimensions}f", *v))
            views.append(
                dict(buffer=0, byteOffset=ofs, byteLength=len(data) - ofs, target=34962)
            )
            a = dict(
                bufferView=len(views) - 1,
                componentType=5126,
                count=len(values),
                type=f"VEC{dimensions}",
            )
            if bounds:
                a.update(
                    min=list(map(min, zip(*values))), max=list(map(max, zip(*values)))
                )
            acc.append(a)
            return len(acc) - 1

        for mat, (col, met, rough) in colors.items():
            for var, base in enumerate(shades if mat == "body" else [col]):
                mat_ids[mat, var] = len(materials)
                materials.append(
                    dict(
                        name=mat,
                        pbrMetallicRoughness=dict(
                            baseColorFactor=[*base, 1],
                            metallicFactor=met,
                            roughnessFactor=rough,
                            **(
                                {"baseColorTexture": {"index": 0}}
                                if mat == "body"
                                else {}
                            ),
                        ),
                    )
                )
        for mat, vertices in self.faces.items():
            pos, nrm = zip(*vertices)
            attrs = dict(POSITION=accessor(pos, True), NORMAL=accessor(nrm))
            if mat == "body":
                attrs["TEXCOORD_0"] = accessor(
                    [((z + 2.5) / 5, y / 2.15) for _, y, z in pos]
                )
            prims.append((mat, attrs))
        meshes = []
        for var in range(len(shades)):
            primitives = []
            for group, attrs in prims:
                mat = group.removeprefix("taxi_")
                if group.startswith("taxi_") and var != 3:
                    continue
                primitives.append(
                    dict(
                        attributes=attrs,
                        material=mat_ids[mat, var if mat == "body" else 0],
                    )
                )
            meshes.append(dict(name=name, primitives=primitives))
        texture = paint_atlas()
        views.append(dict(buffer=0, byteOffset=len(data), byteLength=len(texture)))
        data.extend(texture)
        data.extend(bytes(-len(data) % 4))
        doc = dict(
            samplers=[dict(wrapS=33071, wrapT=33071)],
            textures=[dict(sampler=0, source=0)],
            images=[dict(bufferView=len(views) - 1, mimeType="image/png")],
            asset=dict(version="2.0", generator="Survival Lab street vehicle builder"),
            scene=0,
            scenes=[dict(nodes=[i]) for i in range(len(shades))],
            nodes=[dict(mesh=i) for i in range(len(shades))],
            meshes=meshes,
            materials=materials,
            buffers=[dict(byteLength=len(data))],
            bufferViews=views,
            accessors=acc,
        )
        js = json.dumps(doc, separators=(",", ":")).encode()
        js += b" " * (-len(js) % 4)
        glb = (
            struct.pack("<4sII", b"glTF", 2, 28 + len(js) + len(data))
            + struct.pack("<I4s", len(js), b"JSON")
            + js
            + struct.pack("<I4s", len(data), b"BIN\0")
            + data
        )
        (OUT / f"street-{name}.glb").write_bytes(glb)


def build(name):
    m = Model()
    van = name == "cargo-van"
    # Envelope, wheel radius and axle stations in metres.
    w, length, radius, wheel_z = {
        "sedan": (0.85, 2.28, 0.315, [-1.37, 1.36]),
        "cargo-van": (0.94, 2.39, 0.355, [-1.43, 1.47]),
        "wagon": (0.86, 2.32, 0.322, [-1.39, 1.36]),
        "compact": (0.80, 1.97, 0.302, [-1.16, 1.17]),
    }[name]
    waist = 1.08 if van else 0.86
    # Vary the rocker height through each arch, leaving real clearance around each tire.
    zs = sorted(
        {
            -length,
            -length + 0.17,
            length - 0.16,
            length,
            *[
                c + dz
                for c in wheel_z
                for dz in (-0.41, -0.36, -0.26, -0.12, 0, 0.12, 0.26, 0.36, 0.41)
            ],
        }
    )
    rings = []
    for z in zs:
        u = max(0, (abs(z) - (length - 0.42)) / 0.42)
        low = 0.28 if van else 0.245
        for c in wheel_z:
            d = abs(z - c)
            if d < radius + 0.068:
                low = max(low, radius + sqrt((radius + 0.068) ** 2 - d * d))
        rings.append((z, w * (1 - 0.10 * u), low, waist - 0.115 * u, 0.025))
    m.loft("body", rings)
    rear = -2.27 if van else -1.48
    backtop = -2.21 if van else -0.90
    front = 1.66 if van else 1.18
    fronttop = 1.08 if van else 0.49
    high = 2.02 if van else 1.42
    if name == "wagon":
        rear, backtop, high = -2.05, -1.75, 1.52
    elif name == "compact":
        rear, backtop, front, fronttop, high = -1.75, -1.22, 1.04, 0.39, 1.43
    shoulder = w * 0.935
    roof = w * (0.94 if van else 0.78)
    # Four main pillars and roof have real width around the glazing.
    sections = [
        (rear, shoulder, waist),
        (backtop, roof, high),
        (fronttop, roof, high + 0.02),
        (front, shoulder, waist),
    ]
    for a, b in zip(sections, sections[1:]):
        z0, w0, y0 = a
        z1, w1, y1 = b
        m.face(
            "body",
            [(-w0, y0, z0), (w0, y0, z0), (w1, y1, z1), (-w1, y1, z1)],
            (0, 1, 0),
        )
    for side in (-1, 1):
        m.face("body", [(side * t, y, z) for z, t, y in sections], (side, 0, 0))
        if van:
            zglass = [(0.38, 1.54, 0.40, 1.00)]
            # Stamped cargo door panels and visible centers between mounting brackets.
            for z in (-1.64, -0.64):
                m.box("seal", (side * (shoulder + 0.005), 1.18, z), (0.018, 0.04, 0.65))
                m.box(
                    "steel", (side * (shoulder + 0.004), 0.68, z), (0.013, 0.03, 0.76)
                )
            m.box("seal", (side * shoulder, 1.46, -0.10), (0.026, 0.83, 0.018))
        elif name == "wagon":
            zglass = [
                (-1.92, -1.03, -1.69, -1.03),
                (-0.94, -0.15, -0.94, -0.15),
                (-0.065, 1.03, -0.065, 0.445),
            ]
            for z in (-1.51, 0.22):
                m.box(
                    "seal", (side * roof * 0.80, high + 0.068, z), (0.065, 0.10, 0.09)
                )
            m.box(
                "alloy", (side * roof * 0.80, high + 0.120, -0.65), (0.061, 0.047, 1.85)
            )
        elif name == "compact":
            zglass = [(-1.54, -0.53, -1.16, -0.53), (-0.44, 0.91, -0.44, 0.36)]
        else:
            zglass = [(-1.33, -0.12, -0.85, -0.12), (-0.045, 1.03, -0.045, 0.445)]
        for lo0, lo1, hi0, hi1 in zglass:
            m.glass(
                [
                    (side * (shoulder + 0.008), waist + 0.065, lo0),
                    (side * (shoulder + 0.008), waist + 0.065, lo1),
                    (side * (roof + 0.017), high - 0.065, hi1),
                    (side * (roof + 0.017), high - 0.065, hi0),
                ],
                (side, 0, 0),
            )
        for z in [0.30] if van else [-0.97, 0.02]:
            m.box(
                "seal",
                (side * (w + 0.006), waist - 0.14, z + 0.18),
                (0.018, 0.042, 0.177),
            )
            m.box(
                "alloy",
                (side * (w + 0.017), waist - 0.13, z + 0.18),
                (0.02, 0.021, 0.127),
            )
            m.box("seal", (side * (w + 0.002), waist - 0.29, z), (0.012, 0.36, 0.015))
        m.box(
            "seal",
            (side * (w + 0.018), waist + 0.10, front - 0.36),
            (0.16, 0.045, 0.05),
        )
        m.box(
            "body",
            (side * (w + 0.122), waist + 0.145, front - 0.34),
            (0.15, 0.12, 0.19),
        )
        m.box(
            "glass",
            (side * (w + 0.122), waist + 0.148, front - 0.44),
            (0.115, 0.078, 0.008),
        )
        for z in wheel_z:
            m.wheel(side, z, w, radius)
        m.box("seal", (side * (w + 0.004), waist - 0.22, 0), (0.019, 0.040, 2.06))
        if name == "sedan":
            for i in range(20):
                z = -0.99 + i * 0.10
                m.box(
                    "taxi_livery",
                    (side * (w + 0.019), waist - 0.09, z),
                    (0.010, 0.054, 0.101),
                )
                m.box(
                    "taxi_check",
                    (side * (w + 0.027), waist - 0.10 if i % 2 else waist - 0.076, z),
                    (0.011, 0.024, 0.10),
                )
    for a, b, normal in [
        (sections[0], sections[1], (0, 0.28, -1)),
        (sections[3], sections[2], (0, 0.52, 1)),
    ]:
        z0, w0, y0 = a
        z1, w1, y1 = b
        if van and normal[2] < 0:
            for s in (-1, 1):
                m.box("seal", (s * 0.38, 1.53, -2.279), (0.61, 0.54, 0.026))
                m.box("glass", (s * 0.38, 1.53, -2.297), (0.54, 0.45, 0.016))
            continue
        m.glass(
            [
                (-w0 * 0.92, y0 + 0.047, z0 + normal[2] * 0.009),
                (w0 * 0.92, y0 + 0.047, z0 + normal[2] * 0.009),
                (w1 * 0.91, y1 - 0.055, z1 + normal[2] * 0.017),
                (-w1 * 0.91, y1 - 0.055, z1 + normal[2] * 0.017),
            ],
            normal,
        )
    for end in (-1, 1):
        z = end * length
        m.box("seal", (0, 0.395, z), (w * 1.82, 0.14, 0.10))
        m.box("steel", (0, 0.433, z + end * 0.060), (w * 1.72, 0.040, 0.030))
        for s in (-1, 1):
            cx = s * w * 0.68
            m.box("seal", (cx, waist - 0.21, z + end * 0.012), (0.36, 0.155, 0.04))
            m.box(
                "lamp" if end == 1 else "red",
                (cx, waist - 0.205, z + end * 0.038),
                (0.28, 0.121, 0.045),
            )
            m.box(
                "amber",
                (cx + s * 0.16, waist - 0.208, z + end * 0.044),
                (0.059, 0.106, 0.042),
            )
        m.box("ivory", (0, 0.44, z + end * 0.089), (0.27, 0.115, 0.012))
        if end == 1:
            for i in range(4):
                m.box(
                    "seal",
                    (0, waist - 0.245 + i * 0.030, z + 0.039),
                    (0.62, 0.016, 0.025),
                )
    if name == "sedan":
        m.box("taxi_seal", (0, high + 0.06, -0.17), (0.66, 0.045, 0.27))
        m.box("taxi_ivory", (0, high + 0.145, -0.17), (0.56, 0.16, 0.18))
        m.box("taxi_amber", (0, high + 0.16, -0.069), (0.32, 0.086, 0.016))
    m.write(name)


if __name__ == "__main__":
    for name in ("sedan", "cargo-van", "wagon", "compact"):
        build(name)
