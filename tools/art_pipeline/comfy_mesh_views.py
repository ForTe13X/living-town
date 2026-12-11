"""Fit yaw, one scale and screen translation on one alpha mask and evaluate three unseen yaw views.

Coordinates use +Z up and a right-handed azimuth. Input is the TripoSR mesh and four
square RGBA orthographic renders captured at the same camera elevation and scale.
The solid cube is a simple control, fitted independently under identical rules.
"""

import argparse
import hashlib
import json
import math
from pathlib import Path

import numpy as np
import trimesh
from PIL import Image, ImageDraw


def mask(path, side):
    with Image.open(path) as image:
        if image.width != image.height or "A" not in image.getbands():
            raise ValueError("Use square RGBA orthographic renders")
        return (
            np.asarray(image.getchannel("A").resize((side, side), Image.Resampling.BOX))
            >= 128
        )


def axes(yaw, elevation):
    u, v = np.radians([yaw, elevation])
    return np.array(
        [
            [-np.sin(u), np.cos(u), 0],
            [np.cos(u) * np.sin(v), np.sin(u) * np.sin(v), -np.cos(v)],
        ]
    ).T


def fit_scale(xy, target):
    yy, xx = np.nonzero(target)
    if not len(xx):
        raise ValueError("Empty reference mask")
    low = np.array([xx.min(), yy.min()])
    high = np.array([xx.max(), yy.max()])
    ext = xy.max(axis=0) - xy.min(axis=0)
    scale = np.dot(high - low, ext) / np.dot(ext, ext)
    shift = (low + high) / 2 - scale * (xy.max(axis=0) + xy.min(axis=0)) / 2
    return scale, shift


def raster(xy, faces, scale, shift, side):
    points = np.rint(xy * scale + shift).astype(int)
    img = Image.new("1", (side, side), 0)
    draw = ImageDraw.Draw(img)
    # Every triangle contributes to the silhouette, including faces exposed by holes.
    for tri in points[faces].reshape(-1, 6).tolist():
        draw.polygon(tri, fill=1)
    return np.asarray(img, dtype=bool)


def iou(a, b):
    return float(np.logical_and(a, b).sum() / np.logical_or(a, b).sum())


def enclosed_background(foreground):
    # A one-pixel exterior frame also handles objects touching an image border.
    image = Image.fromarray(np.pad(foreground.astype(np.uint8), 1)).copy()
    ImageDraw.floodfill(image, (0, 0), 2)
    return np.asarray(image)[1:-1, 1:-1] == 0


def opening_check(target, prediction):
    source = enclosed_background(target)
    result = enclosed_background(prediction)
    return {
        "reference_enclosed_background_pixels": int(source.sum()),
        "predicted_enclosed_background_pixels": int(result.sum()),
        "overlapping_enclosed_background_pixels": int((source & result).sum()),
    }


def align(mesh, target, elevation):
    xyz = np.asarray(mesh.vertices, dtype=float) - mesh.bounds.mean(axis=0)
    faces = mesh.faces
    best = None

    def evaluate(angle):
        xy = xyz @ axes(angle, elevation)
        scale, shift = fit_scale(xy, target)
        predicted = raster(xy, faces, scale, shift, len(target))
        return iou(predicted, target), angle, float(scale), shift

    for yaw in range(0, 360, 10):
        candidate = evaluate(yaw)
        if best is None or candidate[0] > best[0]:
            best = candidate
    coarse = best[1]
    for yaw in range(coarse - 9, coarse + 10):
        candidate = evaluate(yaw % 360)
        if candidate[0] > best[0]:
            best = candidate
    return xyz, best


def evaluate(mesh, first, heldout, elevation):
    xyz, (score, yaw, scale, shift) = align(mesh, first, elevation)
    predicted = [
        raster(
            xyz @ axes(yaw + k * 90, elevation), mesh.faces, scale, shift, len(first)
        )
        for k in range(4)
    ]
    targets = [first, *[mask(f, len(first)) for f in heldout]]
    scores = [iou(a, b) for a, b in zip(predicted, targets, strict=True)]
    out = {
        "fitted_yaw_degrees": yaw,
        "pixels_per_model_unit": scale,
        "translation_pixels": shift.tolist(),
        "input_iou": score,
        "held_out_ious_90_180_270": scores[1:],
        "held_out_mean_iou": sum(scores[1:]) / 3,
        "enclosed_openings_input_then_held_out": [
            opening_check(b, a) for a, b in zip(predicted, targets, strict=True)
        ],
        "relative_foreground_areas": [
            float(a.sum() / b.sum()) for a, b in zip(predicted, targets, strict=True)
        ],
    }
    return out, predicted, targets


def main():
    import matplotlib

    matplotlib.use("Agg")
    from matplotlib import pyplot as plt
    from matplotlib.patches import Patch

    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mesh", type=Path)
    p.add_argument("input", type=Path)
    p.add_argument("held_out", nargs=3, type=Path)
    p.add_argument("output", type=Path)
    p.add_argument(
        "--elevation", type=float, default=math.degrees(math.atan(1.13 / 2.4))
    )
    p.add_argument("--side", type=int, default=256)
    a = p.parse_args()
    a.output.mkdir(parents=True, exist_ok=True)
    original = mask(a.input, a.side)
    asset = trimesh.load(a.mesh, force="mesh", process=False)
    geom, pred, targets = evaluate(asset, original, a.held_out, a.elevation)
    cube, box, _ = evaluate(trimesh.creation.box(), original, a.held_out, a.elevation)
    info = {
        "evaluation_mask_pixels": [a.side, a.side],
        "alpha_threshold": 128,
        "elevation_degrees": a.elevation,
        "mesh": geom,
        "unit_cube": cube,
        "inputs_sha256": {
            f.name: hashlib.sha256(f.read_bytes()).hexdigest()
            for f in [a.mesh, a.input, *a.held_out]
        },
    }
    (a.output / "silhouette-views.json").write_text(
        json.dumps(info, indent=2) + "\n", encoding="utf-8"
    )
    fig, axs = plt.subplots(2, 4, figsize=(11, 6), facecolor="#fafaf6")
    both, missing, extra = "#647b7d", "#e3a044", "#369a94"
    from matplotlib.colors import to_rgb

    for row, (name, masks) in enumerate([("TripoSR", pred), ("Unit cube", box)]):
        for k, (actual, got) in enumerate(zip(targets, masks, strict=True)):
            ax = axs[row, k]
            pix = np.zeros((*actual.shape, 3))
            pix[:] = to_rgb("#fafaf6")
            for region, col in (
                (actual & got, both),
                (actual & ~got, missing),
                (got & ~actual, extra),
            ):
                pix[region] = to_rgb(col)
            ax.imshow(pix)
            ax.set_axis_off()
            ax.set_title(f"{name} · {iou(actual, got):.3f}", fontsize=11)
            if row == 0:
                ax.text(
                    0.5,
                    1.18,
                    [
                        "Conditioning view",
                        "Held out +90°",
                        "Held out +180°",
                        "Held out +270°",
                    ][k],
                    transform=ax.transAxes,
                    ha="center",
                    fontsize=12,
                    fontweight="semibold",
                )
    fig.legend(
        handles=[
            Patch(color=both, label="Overlap"),
            Patch(color=missing, label="Original only"),
            Patch(color=extra, label="Prediction only"),
        ],
        loc="lower center",
        ncol=3,
        frameon=False,
    )
    fig.tight_layout(rect=(0, 0.06, 1, 0.97))
    fig.savefig(a.output / "silhouette-views.png", dpi=150)
    plt.close(fig)


if __name__ == "__main__":
    main()
