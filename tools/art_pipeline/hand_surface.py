"""Bind-space pigment for the bare hands of the v3 rig.

The palm crosses several UV islands. Fit the folds and nail beds on the
sculpt itself. Use the same landmarks on the two reduced meshes, which
have wrist bones but no separate phalanges.
"""
import numpy as np


def _ramp(v, a, b):
    t = np.clip((v - a) / (b - a), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def _bell(x):
    return np.exp(-np.square(x))


def _near(points, center, size):
    return np.exp(-np.sum(np.square((points - center) / size), axis=1))


def hand_pigment(positions, normals, joints, reference, dominant):
    """Return linear, normalized RGBA8 to multiply by each resident's skin."""
    rgba = np.full((len(positions), 4), 255, dtype=np.uint8)
    for side, sign in (("L_", 1.0), ("R_", -1.0)):
        wrist = joints[side + "Hand"]
        # Use the wrist frame so folded fingers on the reduced models
        # stay inside the transition. The forearm fades to the base colour.
        rel = (positions - wrist[:3, 3]) @ wrist[:3, :3]
        mask = (
            (rel[:, 1] > 0.0) & (rel[:, 1] < 0.24)
            & (abs(rel[:, 0]) < 0.115) & (abs(rel[:, 2]) < 0.12)
        )
        p, n = positions[mask], normals[mask]
        start = _ramp(rel[mask, 1], 0.0, 0.046)
        palm = _ramp((n @ wrist[:3, 0]) * sign, -0.25, 0.7)
        hot = np.zeros(len(p))
        crease = hot.copy()
        nail = hot.copy()
        edge = hot.copy()
        tendon = hot.copy()

        for digit in ("Thumb", "Index", "Middle", "Ring", "Pinky"):
            root, middle, end = [joints[f"{side}{digit}{i}"] for i in (1, 2, 3)]
            mcp, dip = root[:3, 3], end[:3, 3]
            # Shape the base of each finger and the ridge on the back
            # of the hand. End the tendon well before the wrist.
            hot = np.maximum(hot, _near(p, mcp, 0.019))
            if digit != "Thumb":
                ridge = mcp - wrist[:3, 3]
                ridge -= 0.42 * wrist[:3, 2] * (ridge @ wrist[:3, 2])
                t = ((mcp - p) @ ridge) / (ridge @ ridge)
                d = np.linalg.norm(mcp - p - t[:, None] * ridge, axis=1)
                tendon = np.maximum(tendon, _bell(d / 0.010) * _bell((t - 0.26) / 0.26))

            for joint, size in ((middle, 0.013), (end, 0.010)):
                knot = _near(p, joint[:3, 3], size)
                hot = np.maximum(hot, knot)
                along = (p - joint[:3, 3]) @ joint[:3, 1]
                crease = np.maximum(crease, knot * _bell(along / 0.0024))

            # The little nail and thumbnail have different widths. Measure
            # the distal tuft in its own bind frame instead of scaling one decal.
            terminal = dominant[side + digit + "3"]
            tip = (reference[terminal] - dip) @ end[:3, :3]
            length = np.quantile(tip[:, 1], 0.98)
            low, high = np.quantile(tip[:, 2], [0.04, 0.96])
            if length <= 0.0 or high <= low:
                raise ValueError(f"degenerate distal joint {side}{digit}")
            q = (p - dip) @ end[:3, :3]
            along = q[:, 1] / length
            cross = (q[:, 2] - (low + high) * 0.5) / ((high - low) * 0.5)
            dorsal = _ramp(-sign * (n @ end[:3, 0]), 0.38, 0.84)
            bed = np.hypot((along - 0.682) / 0.28, cross / 0.79)
            tuft = _bell(q[:, 0] / 0.016)
            plate = (1.0 - _ramp(bed, 0.74, 1.16)) * dorsal * tuft
            nail = np.maximum(nail, plate)
            edge = np.maximum(edge, _bell((bed - 1.13) / 0.31) * dorsal * tuft)
            hot = np.maximum(hot, _bell((along - 0.69) / 0.39) * _bell(cross) * tuft)

        # Warmth at the joints and pads, cooler translucent keratin,
        # relief in the folds. Keep alpha opaque on every skin tone.
        tint = np.ones_like(p)
        tint -= np.array([0.026, 0.070, 0.081])
        tint -= hot[:, None] * [0.037, 0.235, 0.205]
        tint -= (crease * (0.57 + 0.43 * palm))[:, None] * [0.18, 0.22, 0.20]
        tint += (tendon * (1.0 - palm))[:, None] * [0.046, 0.059, 0.070]
        tint += palm[:, None] * [0.044, 0.019, 0.006]
        tint -= edge[:, None] * [0.145, 0.166, 0.15]
        tint += nail[:, None] * [0.12, 0.204, 0.214]
        tint = 1.0 + start[:, None] * (tint - 1.0)
        rgba[mask, :3] = np.rint(255 * np.clip(tint, 0.56, 1.0)).astype(np.uint8)
    return rgba
