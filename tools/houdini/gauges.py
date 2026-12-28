"""Validate the quantized mesh consumed by Bevy. Runs in hython or Python."""

import json
from collections import Counter
from struct import Struct

from joinery import FINISHES, cross

MAGIC = b"SLFIT001"
HEADER = Struct("<8sI")
VERTEX = Struct("<3h3b2B")
TRIANGLE = Struct("<3H")


def delta(b, a):
    return tuple(v - u for v, u in zip(b, a))


def dot(a, b):
    return sum(v * u for v, u in zip(a, b))


def intersects(face, lo, hi):
    """Positive penetration of a triangle into an open axis-aligned box.

    Test the three box normals first. Most parts are well outside a tray.
    Work in twice the millimetres for exact half-widths and projections.
    """
    for i in range(3):
        if max(p[i] for p in face) <= lo[i] or min(p[i] for p in face) >= hi[i]:
            return False
    centre = tuple(a + b for a, b in zip(lo, hi))
    extent = delta(hi, lo)
    points = [delta(tuple(2 * k for k in p), centre) for p in face]
    edges = [delta(points[i], points[i - 1]) for i in range(3)]
    axes = [cross(edges[0], edges[1])]
    for x, y, z in edges:
        axes.extend(((0, z, -y), (-z, 0, x), (y, -x, 0)))
    for axis in axes:
        if any(axis):
            projection = [dot(p, axis) for p in points]
            radius = dot(tuple(map(abs, axis)), extent)
            if min(projection) >= radius or max(projection) <= -radius:
                return False
    return True


def supports(face, x, z):
    """Is a local point on or inside this upward horizontal triangle?"""
    for i, (px, _, pz) in enumerate(face):
        qx, _, qz = face[i - 1]
        if (px - qx) * (z - qz) > (pz - qz) * (x - qx):
            return False
    return True


def inspect_tray(name, row, faces):
    y, w, front, d, h = row
    # Double positions first, including the asymmetric front/back limits.
    lo = (-w, 2 * y, 2 * (front - d))
    hi = (w, 2 * (y + h), 2 * front)
    decks = []
    for face in faces:
        if all(p[1] == y for p in face):
            if cross(delta(face[1], face[0]), delta(face[2], face[0]))[1] > 0:
                decks.append(face)
        elif intersects([tuple(2 * k for k in p) for p in face], lo, hi):
            raise ValueError(f"{name} at {y} mm obstructed by {face}")
    # Test the front and rear edges and every column centre at each depth.
    for i in range(13):
        x = w * (i - 6) / 12
        for j in range(7):
            z = front - d * j / 6
            if not any(supports(f, x, z) for f in decks):
                raise ValueError(f"{name} missing support at {(x, y, z)}")


def validate(data, drawings):
    """Keep artist edits inside the plan and the working air space clear."""
    magic, length = HEADER.unpack_from(data)
    start = HEADER.size
    offset = start + length
    header = json.loads(data[start:offset])
    if magic != MAGIC or header["finishes"] != [[k, v] for k, v in FINISHES.items()]:
        raise ValueError("Unsupported fitting version or finish schedule")
    catalogue = {d.name: d for d in drawings}
    count = 0
    for info in header["models"]:
        name = info["name"]
        drawing = catalogue.pop(name)
        w, d = info["footprint"]
        n, m = info["vertices"], info["triangles"]
        if (w, d) != (drawing.width, drawing.depth) or not (
            0 < n <= 65535 and 0 < m <= 65535
        ):
            raise ValueError(f"Bad fitting dimensions in {name}")
        vertices = [
            VERTEX.unpack_from(data, offset + i * VERTEX.size) for i in range(n)
        ]
        offset += VERTEX.size * n
        if min(v[1] for v in vertices) != 0:
            raise ValueError(f"Bad floor contact in {name}")
        for x, y, z, a, b, c, finish, light in vertices:
            if (
                2 * abs(x) > w
                or 2 * abs(z) > d
                or y > 2400
                or finish >= len(FINISHES)
                or light < 100
            ):
                raise ValueError(f"Bad corner in {name} at {(x, y, z)}")
            if not 125**2 <= a * a + b * b + c * c <= 129**2:
                raise ValueError(f"Bad normal in {name}")
        edges = Counter()
        faces = []
        for i in range(m):
            ids = TRIANGLE.unpack_from(data, offset)
            offset += TRIANGLE.size
            face = [vertices[j][:3] for j in ids]
            normal = cross(delta(face[1], face[0]), delta(face[2], face[0]))
            if any(dot(normal, vertices[j][3:6]) <= 0 for j in ids):
                raise ValueError(f"Inverted or collapsed triangle {i} in {name}")
            for j, p in enumerate(face):
                edges[face[j - 1], p] += 1
            faces.append(face)
        if any(edges[b, a] != weight for (a, b), weight in edges.items()):
            raise ValueError(f"Open or flipped edges in {name}")
        contact = info.get("contact")
        if bool(contact) != bool(drawing.contact):
            raise ValueError(f"Contact count changed in {name}")
        if contact:
            purpose, x, y, z, turns = contact
            if purpose != drawing.contact[0] or turns not in range(4):
                raise ValueError(f"Wrong contact role or heading for {name}")
            exposed = any(
                all(abs(v[1] - y) <= 1 for v in face)
                and cross(delta(face[1], face[0]), delta(face[2], face[0]))[1] > 0
                and supports(face, x, z)
                for face in faces
            )
            if not exposed or any(
                intersects(f, (x - 45, y + 1, z - 45), (x + 45, y + 180, z + 45))
                for f in faces
            ):
                raise ValueError(f"Unusable {purpose} surface at {(x, y, z)} in {name}")
        picture = info.get("picture")
        if bool(picture) != bool(drawing.picture):
            raise ValueError(f"Missing or unexpected picture in {name}")
        if picture:
            x, lo, hi, z = picture
            # Worldgen tests a 35 mm mask at the narrowest legal width.
            # The visible aperture must fit that sightline and the case.
            if not (
                x == hi - lo
                and 0 < x <= 875
                and 0 < lo < hi < 1000
                and 2 * z == d
                and max(v[1] for v in vertices) == 1000
                and not any(
                    intersects(f, (-x, lo, z - 8), (x, hi, z + 1)) for f in faces
                )
            ):
                raise ValueError(f"Unusable picture in {name}")
        count += len(faces)
        if len(info["trays"]) != len(drawing.trays):
            raise ValueError(f"Wrong number of decks in {name}")
        previous = 0
        for row in info["trays"]:
            y, width, z, depth, h = row
            if (
                not 0 < width <= w
                or not 0 < depth <= d
                or 2 * max(abs(z), abs(z - depth)) > d
                or y <= previous
                or not 0 < h <= 2400 - y
            ):
                raise ValueError(f"Invalid support in {name}")
            inspect_tray(name, row, faces)
            previous = y + h
    if offset != len(data) or catalogue:
        raise ValueError("Incomplete fitting catalogue or trailing bytes")
    return count
