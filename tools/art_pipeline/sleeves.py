"""Fit full-length sleeves between the exported elbow and wrist in bind space."""
import numpy as np


def forearms(doc, inverse_binds):
    joints = doc["skins"][0]["joints"]
    bind = np.linalg.inv(inverse_binds.astype(float).reshape(-1, 4, 4).transpose(0, 2, 1))
    pos = {doc["nodes"][node]["name"]: x[:3, 3] for node, x in zip(joints, bind, strict=True)}
    return [(pos[f"{side}_Forearm"], pos[f"{side}_Hand"]) for side in "LR"]


def _unit(a):
    return a / np.maximum(np.linalg.norm(a, axis=1, keepdims=True), 1e-9)


def fit_sleeve(fields, elbow, wrist):
    """Return whether this mesh contained a cropped long sleeve.

    Keep the armhole, elbow, garment pins, UVs and skin weights. The
    finished cuff stops short of the wrist crease so it won't follow
    the hand into a grip. Skip short sleeves and previously fitted arms.
    """
    span = wrist - elbow
    length = np.linalg.norm(span)
    axis = span / length
    pos = fields["POSITION"]
    delta = pos - elbow
    station = delta @ axis
    radial = delta - station[:, None] * axis
    radius = np.linalg.norm(radial, axis=1)
    active = (station > 0.10 * length) & (radius < 0.40 * length)
    if not active.any():
        return False
    end = station[active].max()
    if not 0.60 * length < end < 0.88 * length:
        return False

    # A fitted shirt needs less ease than a coat. Infer the taper from
    # the actual hem, including decimated, slightly asymmetric cuffs.
    width = np.median(radius[active & (station > end - 0.014)])
    taper = np.clip((width - 0.030) * 12, 0, 0.23)
    travel = length - 0.012 - end
    start = 0.10 * length
    ramp = end - 0.018 - start
    u = np.clip((station[active] - start) / ramp, 0, 1)
    weight = u * u * (3 - 2 * u)
    # Decimation can fold one side of the cuff into the arm. Bring
    # outliers back towards the hem's median, retaining some drape.
    outward = radial[active] / np.maximum(radius[active, None], 1e-6)
    ratio = 0.70 * (1 - taper) * width / np.maximum(radius[active], 1e-6)
    scale_change = (1 - taper) * 0.30 + ratio - 1
    offset = axis * travel + scale_change[:, None] * radial[active]
    pos[active] += offset * weight[:, None]

    # Tangents travel with the surface and normals by the inverse
    # transpose. The radial component contracts only across the axis.
    plane = np.eye(3) - np.outer(axis, axis)
    jac = np.eye(3) + (weight * scale_change)[:, None, None] * plane
    jac -= (weight * ratio)[:, None, None] * outward[:, :, None] * outward[:, None, :]
    rate = 6 * u * (1 - u) / ramp
    jac += (offset * rate[:, None])[:, :, None] * axis
    n = fields["NORMAL"]
    t = fields["TANGENT"]
    n[active] = _unit(np.linalg.solve(jac.transpose(0, 2, 1), n[active, :, None])[:, :, 0])
    t[active, :3] = _unit((jac @ t[active, :3, None])[:, :, 0])
    return True
