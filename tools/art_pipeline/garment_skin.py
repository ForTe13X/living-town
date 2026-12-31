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
    boundary = set()
    for a, b in directed[source[count == 1]]:
        boundary.add((a, b))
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
    return made


def stitch_panels(fields, indices):
    """Zip narrow cracks left between panels after mesh reduction."""
    for _ in range(32):
        if not _stitch_pass(fields, indices):
            return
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


def _midpoints(fields, edges):
    i, j = edges.T
    new = {}
    for key, values in fields.items():
        if key not in ("JOINTS_0", "WEIGHTS_0"):
            v = (values[i].astype(np.float32) + values[j]) * 0.5
            new[key] = np.rint(v).astype(values.dtype) if values.dtype.kind == "u" else v
    n = new["NORMAL"] = _unit(new["NORMAL"], fields["NORMAL"][i])
    t = new["TANGENT"][:, :3]
    t -= (t * n).sum(axis=1, keepdims=True) * n
    t[:] = _unit(t, fields["TANGENT"][i, :3])
    new["TANGENT"][:, 3] = fields["TANGENT"][i, 3]
    joints, weights = (fields[name][edges].reshape(-1, 8) for name in ("JOINTS_0", "WEIGHTS_0"))
    new["JOINTS_0"], new["WEIGHTS_0"] = normalize_skin_weights(joints, weights * 0.5)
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
        fields = _midpoints(fields, edges[cut])
    raise ValueError("Shoulder edge refinement did not converge")
