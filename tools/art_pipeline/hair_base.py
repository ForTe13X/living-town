"""A closed hair base for both resolutions of the v3 head.

The sculpt separates its head-bound base from the free strands at the
empty interval of the strand atlas. Simplifying both together takes most
of the geometry from the base on longer styles, exposing the skull.
"""

import math

import numpy as np


def hair_base(lod: int) -> tuple[dict[str, np.ndarray], np.ndarray]:
    """Sweep from nape to forehead and close the crown with a fan.

    Dimensions are in millimetres in the v3 bind pose. The coarser shell
    gets slightly more clearance at the temples to compensate for the
    longer, flatter chords. The two shapes share the same hairline.
    """
    sides, rings, width, depth, lift = (
        (20, 6, 81.5, 109.5, 0.82), (13, 4, 84, 111, 0.75)
    )[lod]
    # Heights over a half turn from the back, every fifteen degrees.
    hairline = [1571, 1575, 1580, 1595, 1620, 1645, 1655, 1650, 1640, 1644, 1654, 1660, 1660]
    points, normals, tangents, uv, faces = [], [], [], [], []

    def unit(v):
        return v / np.linalg.norm(v)

    for i in range(sides + 1):
        u = i / sides
        theta = math.tau * (i % sides) / sides
        s, c = math.sin(theta), math.cos(theta)
        low = np.interp(24 * min(u, 1 - u), np.arange(13), hairline)
        start = math.asin((low - 1626) / 101)
        along = unit(np.array([width * c, 0, depth * s]))
        for j in range(rings):
            t = j / rings
            phi = start + (math.pi / 2 - start) * t
            y, h = math.sin(phi), math.cos(phi)
            radius = h**lift
            slope = -lift * radius * y / h
            points.append((width * s * radius, 1626 + 101 * y, 35 - depth * c * radius + 3.2 * y))
            up = np.array([width * s * slope, 101 * h, -depth * c * slope + 3.2 * h])
            normals.append(unit(np.cross(up, along)))
            tangents.append((*along, 1))
            uv.append((u, 0.078 - 0.072 * t))
            if i == sides:
                continue
            a = i * rings + j
            b = a + rings
            if j + 1 < rings:
                faces.extend([(a, a + 1, b), (a + 1, b + 1, b)])
            else:
                faces.append((a, (sides + 1) * rings + i, b))

    # Separate UVs and tangents at the pole, identical position and skin.
    for i in range(sides):
        u = (i + 0.5) / sides
        theta = u * math.tau
        points.append((0, 1727, 38.2))
        normals.append((0, 1, 0))
        tangents.append((*unit(np.array([width * math.cos(theta), 0, depth * math.sin(theta)])), 1))
        uv.append((u, 0.006))

    return {
        "POSITION": np.asarray(points, dtype=np.float32) * 0.001,
        "NORMAL": np.asarray(normals, dtype=np.float32),
        "TANGENT": np.asarray(tangents, dtype=np.float32),
        "TEXCOORD_0": np.asarray(uv, dtype=np.float32),
    }, np.asarray(faces, dtype=np.uint32)


def fit_hair(fields, indices, template):
    """Retain the authored length, shape, dye, pins and skin of every loose strand."""
    base, fan = template
    tris = indices.reshape(-1, 3)
    root = fields["TEXCOORD_0"][:, 1] < 0.1
    keep = ~root[tris].any(axis=1)
    if not root.any() or not root[tris[~keep]].all():
        raise ValueError("Expected a separate head-bound base in the v3 hair atlas")
    strands, remap = np.unique(tris[keep], return_inverse=True)
    count = len(base["POSITION"])
    fitted = {}
    for name, data in fields.items():
        if name in base:
            patch = base[name]
        else:
            pinned = data[root]
            if not (pinned == pinned[0]).all():
                raise ValueError(f"Variable {name} in the pinned hair base")
            patch = np.broadcast_to(pinned[0], (count, data.shape[1]))
        fitted[name] = np.concatenate([patch, data[strands]])
    faces = np.concatenate([fan.ravel(), remap.ravel() + count])
    if faces.max() > np.iinfo(indices.dtype).max:
        raise ValueError("Hair exceeds the source index format")
    return fitted, faces.astype(indices.dtype)
