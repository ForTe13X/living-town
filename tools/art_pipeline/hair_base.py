"""A closed hair base for both resolutions of the v3 head.

The sculpt separates its head-bound base from the free strands at the
empty interval of the strand atlas. Simplifying both together takes most
of the geometry from the base on longer styles, exposing the skull.
"""

import math

import numpy as np


SCALP_CENTER = np.array([0., 1.626, .035])
# The other face controls do not substantially displace the hairline.
SCALP_SHAPES = ("pca_00_jaw_width", "pca_06_brow_ridge", "pca_11_face_roundness")


def _rim_samples(lod):
    # Bearings measured from the nape, hairline elevations in mm.
    # Both resolutions keep the ear, sideburn and temple landmarks.
    rim = np.asarray([
        (0, 1559), (20, 1561), (37, 1579), (55, 1606),
        (68, 1616), (79, 1620), (93, 1620), (101, 1615),
        (110, 1603), (125, 1637), (144, 1652), (162, 1656), (180, 1654),
    ])
    half = rim[::1 + lod]
    angle, height = np.concatenate((half, half[-2:0:-1])).T
    theta = np.where(np.arange(len(angle)) < len(half), angle, 360 - angle)
    return np.deg2rad(theta), height * 0.001


def _outer_radius(triangles, origin, direction, *, closed=True, field=None):
    """Intersect rays from inside the head with skin or fitted scalp, in metres."""
    a, b, c = triangles.transpose(1, 0, 2)
    edge1, edge2 = b - a, c - a

    # Each triangle fits inside a sphere about its centroid. Pad it
    # beyond the barycentric edge tolerance. Keep every forward ray
    # within the cone tangent to that sphere, and every ray starting
    # inside it. Only these candidates need exact intersections.
    centre = (a.astype(float) + b + c) / 3
    extent = np.maximum.reduce([((corner - centre)**2).sum(-1) for corner in (a, b, c)])

    def cones(eye):
        axis = centre - eye
        horizon = (axis * axis).sum(-1) - 1.001 * extent - 1e-14
        bound = np.where(horizon > 0, np.sqrt(horizon.clip(min=0)), -np.inf)
        return axis.T, bound

    # All crown and strand rays share one origin. Only the small
    # set of rim probes needs a separate cone per hairline height.
    shared = cones(origin[0]) if len(origin) and np.all(origin == origin[:1]) else None

    def project(o, d):
        axes, bound = shared or cones(o[0])
        row, face = np.nonzero(_unit(d.astype(float, copy=False)) @ axes >= bound)
        p = np.cross(d[row], edge2[face])
        det = (p * edge1[face]).sum(-1)
        valid = abs(det) > 1e-10
        inv = 1.0 / np.where(valid, det, 1.0)
        t = o[row] - a[face]
        u = (t * p).sum(-1) * inv
        q = np.cross(t, edge1[face])
        v = (d[row] * q).sum(-1) * inv
        distance = (edge2[face] * q).sum(-1) * inv
        hit = valid & (u >= -1e-5) & (v >= -1e-5) & (u + v <= 1.00001)
        distance = np.where(hit, distance, 0.)
        far = np.zeros(len(d), distance.dtype)
        np.maximum.at(far, row, distance)
        if field is None:
            return far
        if not np.all(far > 0.):
            raise ValueError("Missing surface at shape sample")
        # Candidate pairs are in ray and face order, like dense argmax.
        best = np.flatnonzero(distance == far[row])
        chosen = best[np.unique(row[best], return_index=True)[1]]
        a0, a1, a2 = field[face[chosen]].transpose(1, 0, 2)
        return a0 + u[chosen, None] * (a1 - a0) + v[chosen, None] * (a2 - a0)

    # Bound transient memory even on the sculpt.
    step = max(1, 512_000 // max(len(a), 1)) if shared else 1
    radius = np.concatenate([
        project(origin[i:i + step], direction[i:i + step])
        for i in range(0, len(direction), step)
    ])
    if field is None and closed and not np.all(radius > 0):
        raise ValueError("Open head surface at hair sample")
    return radius


def scalp_shapes(template, skin, indices, shapes):
    """Transfer the head's shape controls to the fitted shell by barycentric weight."""
    base, _ = template
    origin = SCALP_CENTER
    points = base["POSITION"]
    rays = _unit(points - origin)
    faces = indices.reshape(-1, 3)
    faces = faces[skin[faces, 1].max(axis=1) > 1.54]
    field = shapes.transpose(1, 0, 2).reshape(len(skin), -1)[faces]
    delta = _outer_radius(skin[faces].astype(float), np.tile(origin, (len(rays), 1)), rays, field=field)
    return delta.reshape(len(points), -1, 3).astype(np.float32)


def hair_shapes(points, template, shell):
    """Move the roots with the head. Ease the changes out over the free lengths."""
    base = template[0]["POSITION"]
    count = len(base)
    free = points[count:]
    if not len(free):
        return shell.transpose(1, 0, 2)
    # Interpolate the same shape field on raised locks and on either
    # side of the strand UV seams. Use direction, independent of loft.
    center = SCALP_CENTER
    diff = _unit(free - center)[:, None] - _unit(base - center)
    distance = np.einsum("ijk,ijk->ij", diff, diff)
    w = 1. / (0.002 + distance)**2
    w *= (_smooth((free[:, 1] - 1.475) / 0.092) / w.sum(1))[:, None]
    locks = (w @ shell.reshape(count, -1)).reshape(len(free), -1, 3)
    return np.concatenate([shell, locks.astype(np.float32)]).transpose(1, 0, 2)


def hair_base(lod: int, skin: np.ndarray, indices: np.ndarray, *, rounded=False):
    """Fit the rim to the actual head, then close the crown over the skull."""
    theta, y = _rim_samples(lod)
    # Coarser chords need more loft at the crown. The rim will
    # be sampled again after the rings have been fitted.
    loft = np.asarray((
        (0.6, 6.2, 6.6, 7.6, 8.6),
        (1.8, 10.4, 10.7, 11.4),
    )[lod]) * 0.001
    if rounded:
        # A convex cut needs more samples around the back of the head.
        # Trade a few of its outer strips for rings in the silhouette.
        loft = np.interp(np.linspace(0, 1, (7, 5)[lod]), np.linspace(0, 1, len(loft)), loft)
    sides, rings = len(y), len(loft)
    center = SCALP_CENTER
    tris = skin[indices.reshape(-1, 3)]
    head = tris[tris[:, :, 1].max(axis=1) > y.min() - 0.008].astype(float)
    across = np.stack([np.sin(theta), np.zeros(sides), -np.cos(theta)], axis=1)
    level = np.tile(center, (sides, 1))
    level[:, 1] = y
    edge = _outer_radius(head, level, across)
    start = np.arctan2(y - center[1], edge)

    # Irregular at the temples, evenly spaced at the crown. This
    # prevents a wide, flat spot over the brow on the smaller rig.
    t = np.arange(rings) / rings
    phi = start[:, None] * (1 - t)**1.05 + t * math.pi / 2
    regular = np.arange(sides) * math.tau / sides
    az = theta[:, None] + (regular - theta)[:, None] * np.clip(t * 3, 0, 1)
    rays = np.stack([np.sin(az), np.zeros_like(az), -np.cos(az)], axis=2)
    rays *= np.cos(phi[:, :, None])
    rays[:, :, 1] = np.sin(phi)
    directions = np.concatenate([rays.reshape(-1, 3), [[0.0, 1.0, 0.0]]])
    radius = _outer_radius(head, np.tile(center, (len(directions), 1)), directions)
    surface = center + (radius[:-1].reshape(sides, rings) + loft)[:, :, None] * rays
    top = center + directions[-1] * (radius[-1] + loft[-1])

    # Add one sample per chord along the only open boundary. The
    # upper rings stay sparse. Project this finer edge against the
    # sculpt, then allow enough loft along each chord to clear the skin.
    rim = surface[:, 0]
    mid = (rim + np.roll(rim, -1, axis=0)) * 0.5
    edge = np.stack([rim, mid], axis=1).reshape(-1, 3)
    rays_at_rim = _unit(edge - center)
    radii = _outer_radius(head, np.tile(center, (len(edge), 1)), rays_at_rim)
    edge = center + radii[:, None] * rays_at_rim
    steps = np.linspace(0, 1, 7)[None, :, None]
    samples = (edge[:, None] * (1 - steps) + np.roll(edge, -1, axis=0)[:, None] * steps).reshape(-1, 3)
    along_rim = _unit(samples - center)
    head_depth = _outer_radius(head, np.tile(center, (len(samples), 1)), along_rim)
    depth = (head_depth - np.linalg.norm(samples - center, axis=1)).reshape(len(edge), -1)
    lift = depth.max(axis=1)
    lift = np.maximum(lift, np.roll(lift, 1)) * 1.05 + 0.00055
    edge += lift[:, None] * rays_at_rim
    surface[:, 0] = edge[::2]

    # Smooth along the scalp. The rim's vertical steps must not
    # imprint their angles on the tangent-space strand highlights.
    along = np.stack([np.cos(az), np.zeros_like(az), np.sin(az)], axis=2)
    up = np.gradient(surface, axis=1)
    normal = _unit(np.cross(up, along) + 0.035 * rays)
    tangent = _unit(along - normal * (normal * along).sum(axis=2, keepdims=True))

    points, normals, tangents, uv, faces = [], [], [], [], []
    for i in range(sides + 1):
        k = i % sides
        for j in range(rings):
            points.append(surface[k, j])
            normals.append(normal[k, j])
            tangents.append((*tangent[k, j], 1))
            # One continuous circumference with a split at the nape.
            uv.append((i / sides, 0.041 - 0.023 * t[j]))
            if i == sides:
                continue
            a = i * rings + j
            b = a + rings
            if j + 1 == rings:
                faces.append((a, (sides + 1) * rings + i, b))
                continue
            if j == 0:
                m = (sides + 1) * rings + sides + i
                faces.extend([(a, a + 1, m), (m, a + 1, b + 1), (m, b + 1, b)])
                continue
            # A long diagonal can dip into the temple even when all
            # four corners clear it. Use the shorter chord per panel.
            other = surface[(i + 1) % sides]
            if np.linalg.norm(surface[i, j] - other[j + 1]) < np.linalg.norm(
                surface[i, j + 1] - other[j]
            ):
                faces.extend([(a, a + 1, b + 1), (a, b + 1, b)])
            else:
                faces.extend([(a, a + 1, b), (a + 1, b + 1, b)])

    # Split the pole for UVs and tangents only.
    for i in range(sides):
        u = (i + 0.5) / sides
        points.append(top)
        normals.append((0, 1, 0))
        tangents.append((math.cos(u * math.tau), 0, math.sin(u * math.tau), 1))
        uv.append((u, 0.018))

    for i, point in enumerate(edge[1::2]):
        j = (i + 1) % sides
        points.append(point)
        normals.append(_unit(normal[i, 0] + normal[j, 0]))
        tangents.append((*_unit(tangent[i, 0] + tangent[j, 0]), 1))
        uv.append(((i + 0.5) / sides, 0.041))

    return {
        "POSITION": np.asarray(points, dtype=np.float32),
        "NORMAL": np.asarray(normals, dtype=np.float32),
        "TANGENT": np.asarray(tangents, dtype=np.float32),
        "TEXCOORD_0": np.asarray(uv, dtype=np.float32),
    }, np.asarray(faces, dtype=np.uint32)


def _settle_cards(fields, count, fan):
    """Hold card roots under the shell and let locks emerge over its curve.

    Work only in the thin surface layer. Keep raised curls, the inner
    structure of tied hair, bangs and free lengths outside this projection.
    """
    points = fields["POSITION"]
    if len(points) == count:
        return
    center = SCALP_CENTER
    delta = points[count:] - center
    length = np.linalg.norm(delta, axis=1)
    direction = delta / np.maximum(length[:, None], 1e-6)
    surface = _outer_radius(
        points[fan].astype(float), np.tile(center, (len(delta), 1)), direction, closed=False,
    )
    u, v = fields["TEXCOORD_0"][count:].T
    gap = length - surface
    t = np.clip((v - 0.165) / 0.24, 0.0, 1.0)
    loft = t * t * (3 - 2 * t) * (0.0048 + 0.0008 * np.sin(math.tau * u * 5)) - 0.001
    # A micrometre of slack makes this projection stable on a second
    # run over the published float32 vertices.
    adjust = (
        (surface > 0) & (np.abs(gap) < 0.012)
        & ((gap < loft - 1e-6) | ((v < 0.19) & (gap > loft + 1e-6)))
    )
    moved = np.flatnonzero(adjust) + count
    points[moved] = center + direction[adjust] * (surface[adjust] + loft[adjust])[:, None]

    # Close to the skin, shade along the head. Independent flat
    # highlights on adjacent strips make the silhouette look segmented.
    normal = _unit(direction[adjust] / np.array([0.081, 0.101, 0.109])**2)
    fields["NORMAL"][moved] = normal
    tangent = fields["TANGENT"][moved, :3]
    fields["TANGENT"][moved, :3] = _unit(tangent - (normal * tangent).sum(axis=1)[:, None] * normal)


def _unit(a):
    return a / np.maximum(np.linalg.norm(a, axis=-1, keepdims=True), 1e-9)


def _smooth(t):
    t = np.clip(t, 0, 1)
    return t * t * (3 - 2 * t)


def _coils(template, lod, tapered, full):
    """Fill the volume first. Only the last centimetre is individual locks."""
    base, fan = template
    center = SCALP_CENTER
    delta = base["POSITION"] - center
    d = _unit(delta)
    height = (0.041 - base["TEXCOORD_0"][:, 1]) / 0.023
    # Leave the hairline and sideburns in place. Tapered cuts keep
    # the sides close, while round cuts open quickly above the rim.
    gain = _smooth((height - 0.20) / 0.56) if tapered else 1 - (1 - np.clip(height, 0, 1))**2.5
    loft = (0.043 if full else 0.031) * gain
    wave = np.sin(9 * d[:, 0] + 4 * d[:, 2]) * np.cos(8 * d[:, 2] + 5 * d[:, 1])
    shell = center + delta + d * (loft * (1 + 0.09 * wave))[:, None]

    # Reconstruct the new surface across the UV seam, keeping a
    # little of the original smoothing at the irregular temple edge.
    _, vertex = np.unique(shell.round(6), axis=0, return_inverse=True)
    a, b, c = shell[fan].transpose(1, 0, 2)
    normal = np.zeros_like(shell)
    np.add.at(normal, vertex.reshape(-1)[fan], _unit(np.cross(b-a, c-a))[:, None])
    cap_n = _unit(_unit(normal[vertex.reshape(-1)]) + 0.27 * base["NORMAL"])
    cap_t = base["TANGENT"].copy()
    cap_t[:, :3] = _unit(cap_t[:, :3] - cap_n * (cap_n * cap_t[:, :3]).sum(1)[:, None])

    # Equal area spiral around the head, shared orientation across detail levels.
    count, segments = ((72, 3), (31, 2))[lod]
    i = np.arange(count)
    az = i * math.pi * (3 - math.sqrt(5))
    horizon = 0.49 if tapered else 0.23
    y = horizon + (1 - horizon) * (i + 0.5) / count
    r = np.sqrt(1 - y * y)
    roots = np.stack([np.cos(az) * r, y, np.sin(az) * r], axis=1)
    east = _unit(np.cross([0., 1., 0.], roots))
    north = np.cross(roots, east)
    theta = (0.85 * np.sin(i * 1.87) + (0.50 if full else 0.0))[:, None]
    forward = np.cos(theta) * east + np.sin(theta) * north
    side = np.cross(forward, roots)
    # A shallow arc, narrow at the ends. Project both edges onto the
    # actual triangles, so locks don't float above the decimated shell.
    t = np.linspace(0, 1, segments + 1)[None, :, None]
    arch = np.sin(t * math.pi)
    width = (0.063 + 0.038 * arch) * (1 + lod * 0.22)
    bend = 0.050 * arch * np.cos(i[:, None, None] * 1.39)
    trail = roots[:, None] + (t - 0.5) * 0.34 * forward[:, None]
    sides = np.array([-1., 1.])[None, None, :]
    sweep = (bend + width * sides)[:, :, :, None] * side[:, None, None]
    direction = _unit(trail[:, :, None] + sweep).reshape(-1, 3)
    radius = _outer_radius(shell[fan], np.tile(center, (len(direction), 1)), direction, closed=False)
    clearance = (0.009 + 0.003 * np.sin(i[:, None, None] * 2.08)) * arch - 0.0015
    keep = (radius.reshape(count, -1) > 0).all(axis=1)
    pick = np.repeat(keep, 2 * (segments + 1))
    tips = center + direction * (radius + np.repeat(clearance.ravel(), 2))[:, None]
    normal = _unit(direction / [0.086, 0.103, 0.112])
    tangent = np.repeat(side, 2 * (segments + 1), axis=0)
    tangent = _unit(tangent - (tangent * normal).sum(1)[:, None] * normal)
    uv = np.tile(np.column_stack((np.tile([0.03, 0.97], segments + 1),
                                 np.repeat(0.16 + 0.83 * t.ravel(), 2))), (count, 1))
    # Each strip has two vertices across and two triangles per segment.
    start = len(shell) + np.arange(keep.sum()) * 2 * (segments + 1)
    rows = start[:, None] + 2 * np.arange(segments)
    strips = rows[:, :, None] + [0, 1, 2, 2, 1, 3]
    faces = np.concatenate([fan, strips.reshape(-1, 3)]).astype(fan.dtype)
    attrs = {
        "POSITION": np.concatenate([shell, tips[pick]]),
        "NORMAL": np.concatenate([cap_n, normal[pick]]),
        "TANGENT": np.concatenate([cap_t, np.column_stack((tangent[pick], np.ones(pick.sum())))]),
        "TEXCOORD_0": np.concatenate([base["TEXCOORD_0"], uv[pick]]),
    }
    return {k: a.astype(base[k].dtype) for k, a in attrs.items()}, faces


def coiled_style(style):
    return "voluminous_afro" in style or "tapered_fade_coils" in style


# Unused interval between the scalp and the first authored card, even
# after decimation. Each triangle in the fringe touches one tagged root.
FRINGE_ROOT = 0.109375


def _fringe(template, style, lod, head):
    """Grow small swept locks from the fitted hairline, following the brow."""
    base, fan = template
    u, v = base["TEXCOORD_0"].T
    rim = np.flatnonzero(v > 0.040)
    rim = rim[np.argsort(u[rim])]
    # Both resolutions keep the temple and sideburn landmarks at
    # the same UVs. Sample the same parting and direction on each.
    cut = int(style.split("_")[1])
    variant = int(style.endswith("_v1"))
    rng = np.random.default_rng(cut * 2 + variant)
    n = (36, 18)[lod]
    t = (np.arange(n) + rng.uniform(0.17, 0.83, n)) / n
    x = 0.322 + 0.356 * t
    line = np.column_stack([np.interp(x, u[rim], p) for p in base["POSITION"][rim].T])
    outward = _unit(line - SCALP_CENTER)
    along = _unit(np.cross(outward, [0., 1., 0.]))
    up = _unit(np.cross(along, outward))
    front = _smooth((line[:, 2] - 0.062) / 0.052)

    # Cropped, loose and tied styles have different amounts of free
    # length. Keep the sideburns clear of the cheeks on every cut.
    loose = cut in (3, 5, 6, 7, 8, 9, 10, 15, 21, 22, 23)
    depth = (0.003 + (0.011 if loose else 0.006) * front) * rng.uniform(0.42, 1.12, n)
    reach = (0.010 + 0.010 * front) * rng.uniform(0.67, 1.16, n)
    part = 0.5 if cut >= 13 else (0.68 if variant else 0.32)
    sweep = np.tanh((t - part) * 11.) * (0.004 + front * 0.009)
    sweep += rng.uniform(-0.003, 0.003, n)
    width = rng.uniform(0.004, 0.009, n) * (1 + lod * 0.66)

    # Project the wide end into the shell and the tips onto the actual
    # forehead. A flat extrusion can cut through the curved temples.
    def pair(rise, offset, scale):
        mid = line + up * rise[:, None] + along * offset[:, None]
        span = along * (width * scale)[:, None]
        return np.stack([mid - span, mid + span], axis=1).reshape(-1, 3)

    def project(points, tris, lift):
        d = _unit(points - SCALP_CENTER)
        r = _outer_radius(tris, np.tile(SCALP_CENTER, (len(d), 1)), d, closed=False)
        return SCALP_CENTER + d * (r + lift)[:, None], r

    a, crown = project(pair(reach, -0.65 * sweep, 1.), base["POSITION"][fan], -0.0002)
    b, brow = project(pair(-depth, 0.35 * sweep, 0.23), head, 0.0036)
    valid = ((crown > 0) & (brow > 0)).reshape(-1, 2).all(1)
    p = np.stack([a.reshape(n, 2, 3), b.reshape(n, 2, 3)], axis=1)[valid].reshape(-1, 3)
    normal = _unit((p - SCALP_CENTER) / np.array([0.081, 0.101, 0.109])**2)
    across = np.repeat(along[valid], 4, axis=0)
    tangent = _unit(across - (normal * across).sum(1)[:, None] * normal)
    uv = np.array([[0.08, FRINGE_ROOT], [0.92, FRINGE_ROOT], [0.19, 0.79], [0.81, 0.79]])
    faces = np.arange(0, len(p), 4)[:, None, None] + [[0, 1, 2], [2, 1, 3]]
    return {
        "POSITION": p,
        "NORMAL": normal,
        "TANGENT": np.column_stack([tangent, np.ones(len(p))]),
        "TEXCOORD_0": np.tile(uv, (len(p) // 4, 1)),
    }, faces.ravel()


# Atlas gap between the hem of the fitted scalp and the first sculpted lock.
NAPE_ROOT = 0.125


def _nape(fields, count, fan, lod):
    """Grow a backing from the skull into a broad fall of loose locks.

    The card tips set both the spread and length. A braid or tied tail
    is narrow below the occiput and should keep the sides of the neck bare.
    """
    points = fields["POSITION"]
    loose = points[count:].astype(float)
    tail = loose[(loose[:, 1] < 1.536) & (loose[:, 2] < -0.024)]
    if not len(tail):
        return None
    left, right = np.quantile(tail[:, 0], (0.1, 0.9))
    if min(-left, right) < 0.04:
        return None
    # Sample the same profile on both rigs. The last row sits inside
    # the wispy tips, leaving the silhouette to the authored locks.
    # Decimation removes many intermediate rows. Measure from the end
    # of the cut rather than weighting levels by surviving vertex counts.
    tip = min(1.49, tail[:, 1].min() + 0.032)
    steps = math.ceil((1.545 - tip) / (0.042, 0.060)[lod])
    levels = np.r_[[1.700, 1.665, 1.623, 1.584], np.linspace(1.545, tip, steps + 1)]
    s = np.linspace(-1., 1., (13, 9)[lod])
    released = _smooth((1.608 - levels[:, None]) / 0.11)
    angle = s * (1.1 - released * 0.18)
    # A slight bias follows the side of the part. Fade that out at the ends.
    bias = np.clip((left + right) * 3, -0.09, 0.09)
    angle += (1 - s * s) * released * bias
    axis = np.stack([np.sin(angle), np.zeros_like(angle), -np.cos(angle)], axis=2)
    origins = np.zeros_like(axis)
    origins[:, :, 1] = levels[:, None]
    origins[:, :, 2] = 0.026
    skull = _outer_radius(points[fan].astype(float), origins.reshape(-1, 3),
                           axis.reshape(-1, 3), closed=False).reshape(angle.shape)
    locks = loose[loose[:, 2] < 0]
    radius = np.hypot(locks[:, 0], locks[:, 2] - 0.026)
    w = np.exp(-0.5 * ((levels[:, None] - locks[:, 1]) / 0.025)**2)
    behind = (w @ radius) / w.sum(1) - 0.009
    # Start below the upper shell and emerge under the free lengths.
    rise = _smooth((1.700 - levels[:, None]) / 0.085)
    distance = np.maximum(skull + 0.005 * rise - 0.002, behind[:, None])
    wave = np.sin(4.8 * s + bias * 14) + 0.7 * np.sin(12 * s)
    surface = origins + axis * (distance + 0.0018 * rise * wave)[:, :, None]
    taper = _smooth((1.575 - levels[:, None]) / (1.575 - tip))
    surface[:, :, 1] += taper * (0.007 * wave + 0.012 * s * s)

    along = np.gradient(surface, axis=1)
    down = np.gradient(surface, axis=0)
    normals = _unit(np.cross(along, down))
    directions = _unit(along)
    uv = np.empty((*angle.shape, 2))
    uv[:, :, 0] = 0.50 + 0.43 * s
    uv[:, :, 1] = np.linspace(NAPE_ROOT, 0.56, len(levels))[:, None]
    uv[-1, :, 1] = 0.82
    grid = np.arange(angle.size).reshape(angle.shape)
    a = grid[:-1, :-1].ravel()
    b = a + len(s)
    triangles = np.column_stack([a, a + 1, b, b, a + 1, b + 1])
    # Inherit the actual skinning palette of the nearest lock. The far
    # skeleton, for example, has only one neck joint.
    p = surface.reshape(-1, 3)
    donor = count + np.argmin(np.sum((p[:, None] - loose)**2, axis=2), axis=1)
    layer = {k: data[donor] for k, data in fields.items()}
    layer.update(POSITION=p, NORMAL=normals.reshape(-1, 3), TEXCOORD_0=uv.reshape(-1, 2),
                 TANGENT=np.column_stack([directions.reshape(-1, 3), np.ones(len(p))]))
    return layer, triangles.ravel()


def fit_hair(fields, indices, template, style, lod, head):
    """Keep authored locks on long cuts and fit short curls to the new shell."""
    base, fan = template
    tris = indices.reshape(-1, 3)
    root = fields["TEXCOORD_0"][:, 1] < 0.1
    keep = ~root[tris].any(axis=1)
    if not root.any() or not root[tris[~keep]].all():
        raise ValueError("Expected a separate head-bound base in the v3 hair atlas")
    # Refit only the authored strands. Rebuild the procedural edge so
    # changes in the head or style never leave duplicate cards behind.
    v = fields["TEXCOORD_0"][:, 1]
    generated = (v == FRINGE_ROOT) | (v == NAPE_ROOT)
    # Each new strip is a separate component. Follow it to its free ends
    # even after vertex remapping or a change to the number of rows.
    while True:
        patch = generated[tris].any(axis=1)
        if generated[tris[patch]].all():
            break
        generated[tris[patch]] = True
    keep &= ~patch
    if coiled_style(style):
        base, fan = _coils(template, lod, "tapered" in style, style.endswith("_v1"))
        keep[:] = False
        root[:] = True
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
    _settle_cards(fitted, count, fan)
    faces = np.concatenate([fan.ravel(), remap.ravel() + count])
    patches = []
    if not coiled_style(style) and "buzz_crop" not in style:
        patches.append(_fringe(template, style, lod, head))
        nape = _nape(fitted, count, fan, lod)
        if nape is not None:
            patches.append(nape)
    for edge, edge_faces in patches:
        faces = np.concatenate([faces, edge_faces + len(fitted["POSITION"])])
        for name, data in fitted.items():
            extra = edge.get(name)
            if extra is None:
                extra = np.broadcast_to(data[0], (len(edge["POSITION"]), data.shape[1]))
            fitted[name] = np.concatenate([data, extra.astype(data.dtype, copy=False)])
    if faces.max() > np.iinfo(indices.dtype).max:
        raise ValueError("Hair exceeds the source index format")
    return fitted, faces.astype(indices.dtype)
