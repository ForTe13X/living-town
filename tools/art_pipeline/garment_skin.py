"""Keep a skinned panel close to the surface between its corner joints."""

import numpy as np


def normalize_skin_weights(joints: np.ndarray, weights: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Merge duplicate joint slots per vertex, keep top-4 sorted descending, normalize to 1.0."""
    n = joints.shape[0]
    out_j = np.zeros((n, 4), dtype=np.uint8)
    out_w = np.zeros((n, 4), dtype=np.float32)
    for vi in range(n):
        acc: dict[int, float] = {}
        for sl in range(joints.shape[1]):
            wv = float(weights[vi, sl])
            if wv > 1e-7:
                ji = int(joints[vi, sl])
                acc[ji] = acc.get(ji, 0.0) + wv
        if not acc:
            out_j[vi, 0] = 0
            out_w[vi, 0] = 1.0
            continue
        top4 = sorted(acc.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
        tot = sum(v for _, v in top4)
        if tot <= 1e-7:
            out_j[vi, 0] = 0
            out_w[vi, 0] = 1.0
        else:
            row_w = np.zeros(4, dtype=np.float32)
            already_unit = len(acc) <= 4 and abs(tot - 1.0) <= 1e-6
            for k, (ji, wv) in enumerate(top4):
                out_j[vi, k] = ji
                row_w[k] = np.float32(wv if already_unit else (wv / tot))
            # Enforce exact float32 fixed-point sum == 1.0 for bit-exact idempotency
            tail_sum = np.float32(row_w[1] + row_w[2] + row_w[3])
            row_w[0] = np.float32(max(0.0, 1.0 - float(tail_sum)))
            out_w[vi] = row_w
    return out_j, out_w


def _stitch_pass(fields, indices):
    # Classify edges by position, so a UV split that is already sewn
    # does not create a boundary. Keep texture and tangent charts distinct.
    p = fields["POSITION"]
    _, first, vertex = np.unique(
        np.rint(p * 100_000).astype(np.int32), axis=0,
        return_index=True, return_inverse=True,
    )
    vertex = vertex.reshape(-1)
    xyz = p[first].astype(np.float64)
    triangles = vertex[indices.reshape(-1, 3)]
    directed = np.stack((triangles, np.roll(triangles, -1, axis=1)), axis=-1).reshape(-1, 2)
    edges, source, count = np.unique(
        np.sort(directed, axis=1), axis=0, return_index=True, return_counts=True,
    )
    links = [set() for _ in first]
    for a, b in edges:
        links[a].add(b)
        links[b].add(a)
    incoming, outgoing = {}, {}
    boundary = {}
    for offset in source[count == 1]:
        a, b = directed[offset]
        boundary[a, b] = int(offset)
        incoming.setdefault(b, []).append(a)
        outgoing.setdefault(a, []).append(b)

    # Two open half-edges meet at a shared vertex and run in opposite
    # directions up the same narrow slit. Proximity alone would stitch
    # neighbouring layers together at a hem, pocket or folded-down collar.
    choices = set()
    for root, before in incoming.items():
        for a in before:
            for b in outgoing.get(root, ()):
                if a == b or b in links[a]:
                    continue
                gap = np.linalg.norm(xyz[a] - xyz[b])
                if gap > 0.0032 or gap > 0.18 * np.linalg.norm(xyz[a] - xyz[root]):
                    continue
                if fields["NORMAL"][first[a]] @ fields["NORMAL"][first[b]] < 0.70:
                    continue
                choices.add((gap, min(a, b), max(a, b)))

    # Do not create a third face on an edge, collapse a triangle or
    # turn over a short panel while joining its longer neighbour.
    def area(t):
        return np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0])

    used = set()
    made = 0
    for _, a, b in sorted(choices):
        if a in used or b in used:
            continue
        if not all(((a, k) in boundary and (k, b) in boundary)
                   or ((b, k) in boundary and (k, a) in boundary) for k in links[a] & links[b]):
            continue
        patch = triangles[((triangles == a) | (triangles == b)).any(axis=1)]
        start = xyz[patch]
        mid = (xyz[a] + xyz[b]) * 0.5
        end = start.copy()
        end[(patch == a) | (patch == b)] = mid
        old, new = area(start), area(end)
        if np.any((old * new).sum(axis=1) <= 0.25 * (old * old).sum(axis=1)):
            continue
        both = (vertex == a) | (vertex == b)
        p[both] = mid
        x, y = first[[a, b]]
        ids = fields["JOINTS_0"]
        weights = fields["WEIGHTS_0"]
        ids[both], weights[both] = normalize_skin_weights(
            ids[[x, y]].reshape(1, -1), weights[[x, y]].reshape(1, -1) * 0.5
        )
        used.update({a, b} | links[a] | links[b])
        made += 1
    if made:
        return None
    # Use only simple closed boundaries. A slit has two chains that
    # advance monotonically along the same axis, in opposite directions.
    following = {
        a: vs[0] for a, vs in outgoing.items()
        if len(vs) == 1 and len(incoming.get(a, ())) == 1
    }
    return _conform_seams(fields, indices, first, triangles, links, boundary, following)


def _conform_seams(fields, indices, first, triangles, links, boundary, following):
    p = fields["POSITION"]
    xyz = p[first].astype(np.float64)
    faces = indices.reshape(-1, 3)
    samples, replacements = [], {}
    while following:
        a = next(iter(following))
        loop = []
        while a in following:
            loop.append(a)
            a = following.pop(a)
        # Bound this local repair to small reductions. Large openings
        # include necks and cuffs even when folded nearly flat.
        if a != loop[0] or not 3 <= len(loop) <= 8:
            continue
        offsets = [boundary[u, v] for u, v in zip(loop, loop[1:] + loop[:1])]
        splits = _seam_splits(xyz, triangles, links, loop, offsets)
        if not splits:
            continue
        for offset, inside, fractions in splits:
            index, side = divmod(offset, 3)
            u, v, w = faces[index, [side, (side + 1) % 3, side - 1]]
            chain = [u]
            for c, t in zip(inside, fractions, strict=True):
                chain.append(len(p) + len(samples))
                samples.append((u, v, t, first[c]))
            chain.append(v)
            replacements[index] = [(x, y, w) for x, y in zip(chain, chain[1:])]
    if not samples:
        return fields, indices
    if len(p) + len(samples) - 1 > np.iinfo(faces.dtype).max:
        raise ValueError("Panel split exceeds the garment index format")
    # Match the position and skin of each inserted corner exactly. Keep
    # the texture coordinates and tangent frame of its own chart.
    u, v, t, corners = zip(*samples, strict=True)
    fitted = _edge_samples(
        fields, np.column_stack((u, v)), np.asarray(t, np.float32)[:, None], list(corners)
    )
    result = [tri for i, face in enumerate(faces) for tri in replacements.get(i, (face,))]
    return fitted, np.asarray(result, dtype=faces.dtype).reshape(-1)


def _seam_splits(xyz, triangles, links, loop, offsets):
    """Conform both sides of a narrow slit or leave the entire opening alone."""
    points = xyz[loop]
    distances = np.linalg.norm(points[:, None] - points, axis=2)
    i, j = np.unravel_index(distances.argmax(), distances.shape)
    length = distances[i, j]
    axis = (points[j] - points[i]) / length
    along = (points - points[i]) @ axis
    width = np.linalg.norm(points - points[i] - along[:, None] * axis, axis=1)
    order = np.argsort(along)
    if width.max() > min(0.009, 0.065 * length) or np.diff(along[order]).min() < 0.002:
        return None
    # No new edge may coincide with a diagonal already in the mesh.
    ring = np.asarray(loop)
    for a, b in zip(order, order[1:]):
        if (a - b) % len(loop) not in (1, len(loop) - 1) and ring[b] in links[ring[a]]:
            return None
    # Along a slit, each interval between consecutive ranks must be
    # covered exactly twice. Reject a panel that doubles back.
    ranks = np.argsort(order)
    travel = np.diff(np.append(ranks, ranks[0]))
    if np.abs(travel).sum() != 2 * (len(loop) - 1):
        return None
    outer = triangles[np.asarray(offsets) // 3]
    x, y, z = xyz[outer].transpose(1, 0, 2)
    normals = np.cross(y - x, z - x)
    size = np.linalg.norm(normals, axis=1, keepdims=True)
    if (size < 1e-10).any():
        return None
    normals /= size
    # Do not sew a folded cuff or surfaces facing different ways.
    if (normals @ normals.T).min() < 0.70:
        return None
    splits = []
    fans = set()
    for k, delta in enumerate(travel):
        if abs(delta) == 1:
            continue
        step = 1 if delta > 0 else -1
        interior = order[ranks[k] + step:ranks[k] + delta:step]
        inside = ring[interior]
        other = outer[k, offsets[k] % 3 - 1]
        if other in ring:
            return None
        for c in inside:
            if c in links[other] or (other, c) in fans:
                return None
            fans.add((other, c))
        chain = points[[k, *interior, (k + 1) % len(loop)]]
        areas = np.cross(np.diff(chain, axis=0), xyz[other] - chain[:-1])
        if np.any(areas @ normals[k] <= 0.7 * np.linalg.norm(areas, axis=1)):
            return None
        fractions = (along[interior] - along[k]) / (along[(k + 1) % len(loop)] - along[k])
        splits.append((offsets[k], inside, fractions))
    return splits


def stitch_panels(fields, indices):
    """Zip narrow cracks, then match unequal edges after mesh reduction."""
    for _ in range(32):
        result = _stitch_pass(fields, indices)
        if result is not None:
            return result
    raise ValueError("Garment seam repair did not converge")


def arm_membership(doc):
    """Movement of either upper arm carries its whole subtree."""
    nodes = doc["nodes"]
    palette = doc["skins"][0]["joints"]

    def descendants(root):
        yield root
        for child in nodes[root].get("children", []):
            yield from descendants(child)

    sides = []
    for side in ("L", "R"):
        arm = next(k for k in palette if nodes[k]["name"] == f"{side}_UpperArm")
        bones = set(descendants(arm))
        sides.append([float(k in bones) for k in palette])
    return np.array(sides, np.float32).T


def shoulder_error(fields, edges, arms):
    """Midpoint error in metres for a unit change of the arm rotation.

    Linear skinning interpolates both position and weight. The chord between
    posed ends misses the skinned midpoint by (w1-w0)*(R-I)*(p1-p0)/4.
    Use the arm's total weight so elbow and wrist influences count once.
    """
    mix = (arms[fields["JOINTS_0"]] * fields["WEIGHTS_0"][:, :, None]).sum(axis=1)
    i, j = edges.T
    span = np.linalg.norm(fields["POSITION"][j] - fields["POSITION"][i], axis=1)
    return 0.25 * span * np.max(np.abs(mix[j] - mix[i]), axis=1)


def _triangles(faces, mid, points):
    result = []
    for face, cuts in zip(faces.tolist(), mid.tolist(), strict=True):
        count = sum(i >= 0 for i in cuts)
        if not count:
            result.append(face)
            continue
        if count == 3:
            a, b, c = face
            x, y, z = cuts
            result.extend(((a, x, z), (x, b, y), (z, y, c), (x, y, z)))
            continue
        # Rotate, never reflect. Begin with the first split edge.
        i = next(i for i in range(3) if cuts[i] >= 0 and cuts[i - 1] < 0)
        a, b, c = face[i:] + face[:i]
        x, y, _ = cuts[i:] + cuts[:i]
        if count == 1:
            result.extend(((a, x, c), (x, b, c)))
        else:
            result.append((x, b, y))
            if np.linalg.norm(points[b] - points[a]) >= np.linalg.norm(points[b] - points[c]):
                result.extend(((a, x, c), (x, y, c)))
            else:
                result.extend(((a, x, y), (a, y, c)))
    return np.array(result, dtype=faces.dtype).reshape(-1)


def _unit(vectors, fallback):
    norm = np.linalg.norm(vectors, axis=1, keepdims=True)
    return np.divide(vectors, norm, out=fallback.copy(), where=norm > 1e-6)


def _edge_samples(fields, edges, fraction=0.5, corners=None):
    i, j = edges.T
    new = {}
    for key, values in fields.items():
        if key not in ("JOINTS_0", "WEIGHTS_0"):
            v = values[i].astype(np.float32) * (1. - fraction) + values[j] * fraction
            new[key] = np.rint(v).astype(values.dtype) if values.dtype.kind == "u" else v
    n = new["NORMAL"] = _unit(new["NORMAL"], fields["NORMAL"][i])
    if "TANGENT" in fields:
        t = new["TANGENT"][:, :3]
        t -= (t * n).sum(axis=1, keepdims=True) * n
        t[:] = _unit(t, fields["TANGENT"][i, :3])
        new["TANGENT"][:, 3] = fields["TANGENT"][i, 3]
    if corners is None:
        joints, weights = (fields[name][edges].reshape(-1, 8) for name in ("JOINTS_0", "WEIGHTS_0"))
        new["JOINTS_0"], new["WEIGHTS_0"] = normalize_skin_weights(joints, weights * 0.5)
    else:
        for key in ("POSITION", "JOINTS_0", "WEIGHTS_0"):
            new[key] = fields[key][corners]
    return {k: np.concatenate((a, new[k])) for k, a in fields.items()}


def refine_shoulders(fields, indices, arms, limit=0.018):
    """Split only affected edges. Each side of a UV seam keeps its own attributes."""
    for _ in range(8):
        faces = indices.reshape(-1, 3)
        directed = np.stack((faces, np.roll(faces, -1, axis=1)), axis=-1)
        edges, inverse = np.unique(np.sort(directed.reshape(-1, 2), axis=1), axis=0, return_inverse=True)
        cut = shoulder_error(fields, edges, arms) > limit
        if not np.any(cut):
            return fields, indices
        p = fields["POSITION"]
        # Split both sides even when an exporter stores independent skin data.
        vertex = np.unique(np.rint(p * 100_000).astype(np.int32), axis=0, return_inverse=True)[1].reshape(-1)
        shared = np.unique(np.sort(vertex[edges], axis=1), axis=0, return_inverse=True)[1].reshape(-1)
        cut = np.isin(shared, shared[cut])
        mid = np.full(len(edges), -1, dtype=np.int64)
        mid[cut] = len(p) + np.arange(np.count_nonzero(cut))
        indices = _triangles(faces, mid[inverse].reshape(-1, 3), p)
        fields = _edge_samples(fields, edges[cut])
    raise ValueError("Shoulder edge refinement did not converge")
