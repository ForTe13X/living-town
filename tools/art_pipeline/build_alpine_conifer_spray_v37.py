#!/usr/bin/env python3
"""Bake the green and snow-covered conifer sprays used by regional and alpine trees.

Run python tools/art_pipeline/build_alpine_conifer_spray_v37.py to rebuild
both material triplets and the local inspection sheet.
"""
from __future__ import annotations

import argparse
import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

from build_ground_soils import srgb_to_linear
from foliage_mips import spray_levels
from ktx2_io import batch_encode_raw_mips, queue_triplet

SIZE = 1024
CUTOFF = 0.42


def draw_needle_spray(seed: int, snow_laden: bool) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Return a seeded bough's colour and opacity, height and roughness in [0, 1]."""
    rng = np.random.default_rng(seed)

    img = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    h_img = Image.new("L", (SIZE, SIZE), 0)
    r_img = Image.new("L", (SIZE, SIZE), 188)  # ~0.74 default roughness

    draw = ImageDraw.Draw(img)
    hdraw = ImageDraw.Draw(h_img)
    rdraw = ImageDraw.Draw(r_img)

    # Helper to sample quadratic Bezier
    def quad_pts(p0, p1, p2, steps: int):
        ts = np.linspace(0.0, 1.0, steps)
        pts = []
        for t in ts:
            x = (1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * p1[0] + t * t * p2[0]
            y = (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * p1[1] + t * t * p2[1]
            pts.append((float(x), float(y)))
        return pts

    def paint_needles_along_shoot(pts, needle_len_base: float, density: int, depth_shade: float):
        n_seg = len(pts) - 1
        for k in range(density):
            u = (k + rng.uniform(0.0, 0.85)) / max(1, density)
            idx = min(n_seg - 1, int(u * n_seg))
            frac = u * n_seg - idx
            ax, ay = pts[idx]
            bx, by = pts[idx + 1]
            ox = ax + (bx - ax) * frac
            oy = ay + (by - ay) * frac
            tx = bx - ax
            ty = by - ay
            ang_shoot = math.atan2(ty, tx)

            for side in (-1.0, 1.0):
                spread = side * rng.uniform(0.36, 1.08) + rng.uniform(-0.14, 0.14)
                ang = ang_shoot + spread
                # Shorter needles toward shoot tip for authentic tapered pine plume
                taper = 1.0 - 0.52 * (u ** 1.4)
                nlen = needle_len_base * taper * rng.uniform(0.72, 1.24)
                ex = ox + math.cos(ang) * nlen
                ey = oy + math.sin(ang) * nlen
                mx = (ox + ex) * 0.5 + math.cos(ang + side * 0.35) * (nlen * 0.08)
                my = (oy + ey) * 0.5 + math.sin(ang + side * 0.35) * (nlen * 0.08)

                # Emit brighter needle tips, leaving the tint to the species.
                val = (0.52 + 0.58 * u + rng.uniform(-0.05, 0.05)) * depth_shade
                r = int(np.clip(152 * val + rng.uniform(-10, 10), 42, 238))
                g = int(np.clip(186 * val + rng.uniform(-8, 10), 60, 248))
                b = int(np.clip(150 * val + rng.uniform(-10, 10), 40, 222))
                w = int(rng.choice([2, 3, 3, 4]))

                # Draw slight curved 2-segment needle with bright tip highlight
                draw.line([(ox, oy), (mx, my), (ex, ey)], fill=(r, g, b, 255), width=w)
                # Subtle brighter waxy tip
                tr = min(255, int(r * 1.12))
                tg = min(255, int(g * 1.10))
                tb = min(255, int(b * 1.08))
                draw.line([(mx, my), (ex, ey)], fill=(tr, tg, tb, 255), width=max(1, w - 1))

                # Height map ridge along needle spine + waxy specular roughness
                h_val = int(np.clip((118 + 95 * u + rng.uniform(-22, 22)) * depth_shade, 30, 245))
                hdraw.line([(ox, oy), (mx, my), (ex, ey)], fill=h_val, width=w)
                r_val = int(np.clip(158 + rng.uniform(-18, 22), 128, 210))
                rdraw.line([(ox, oy), (mx, my), (ex, ey)], fill=r_val, width=w)

    spine = quad_pts((512, 988), (496, 560), (514, 132), 24)

    # Alternate shelves along the leader. Each bears tighter forks whose
    # directions follow the local tangent, even on a bowed branch.
    shoots = []
    rows = 16
    for i in range(rows):
        frac = 0.125 + 0.82 * (i + rng.uniform(-0.32, 0.32)) / (rows - 1)
        base = spine[round(frac * (len(spine) - 1))]
        side = -1.0 if i % 2 == 0 else 1.0
        envelope = math.sin(math.pi * (0.095 + 0.89 * frac)) ** 0.72
        reach = (327 * envelope + 59) * rng.uniform(0.67, 1.12)
        angle = rng.uniform(0.40, 0.77) + 0.17 * frac
        tip = (
            base[0] + reach * side * math.cos(angle),
            max(61.0, base[1] - reach * math.sin(angle)),
        )
        mid = (base[0] + side * reach * 0.48, base[1] - reach * rng.uniform(0.02, 0.40))
        branch = quad_pts(base, mid, tip, 15)
        shade = rng.uniform(0.50, 0.9) + 0.18 * frac
        shoots.append((branch, 21.0, round(reach / 5), shade, 6))
        count = round(reach / 25)
        for j in range(count):
            u = 0.16 + 0.68 * (j + rng.uniform(-0.34, 0.34)) / max(1, count - 1)
            k = max(1, min(len(branch) - 2, round(u * (len(branch) - 1))))
            root = branch[k]
            dx = branch[k + 1][0] - branch[k - 1][0]
            dy = branch[k + 1][1] - branch[k - 1][1]
            sign = side * (-1 if j % 2 else 1)
            theta = math.atan2(dy, dx) + sign * rng.uniform(0.35, 1.04)
            length = reach * rng.uniform(0.21, 0.53) * (1.0 - 0.5 * u)
            tx = np.clip(root[0] + length * math.cos(theta), 99, SIZE - 99)
            ty = np.clip(root[1] + length * math.sin(theta), 53, SIZE - 91)
            ctrl = (
                0.5 * (root[0] + tx) + side * length * 0.16,
                0.5 * (root[1] + ty) + length * 0.12,
            )
            spray = quad_pts(root, ctrl, (tx, ty), 8)
            tone = shade * rng.uniform(0.83, 1.32)
            needles = 32 * rng.uniform(0.7, 1.15)
            shoots.append((spray, needles, round(length / 2.3), tone, 3))

    # Paint shaded back needles first
    for pts, nlen, dens, shade, _ in shoots:
        paint_needles_along_shoot(pts, nlen * 1.08, int(dens * 0.78), shade * 0.72)

    # Paint central woody reddish-brown bark stem & lateral woody twigs
    for k in range(len(spine) - 1):
        w_stem = max(3, int(15 - 12 * (k / len(spine))))
        draw.line([spine[k], spine[k + 1]], fill=(96, 66, 44, 255), width=w_stem)
        hdraw.line([spine[k], spine[k + 1]], fill=185, width=w_stem)
        rdraw.line([spine[k], spine[k + 1]], fill=224, width=w_stem)
    for pts, _, _, _, twig_w in shoots:
        for k in range(len(pts) - 1):
            w_t = max(2, int(twig_w * (1.0 - 0.65 * k / len(pts))))
            draw.line([pts[k], pts[k + 1]], fill=(104, 74, 48, 255), width=w_t)
            hdraw.line([pts[k], pts[k + 1]], fill=165, width=w_t)
            rdraw.line([pts[k], pts[k + 1]], fill=218, width=w_t)

    # Paint crisp foreground needle clusters & terminal leader plume
    for pts, nlen, dens, shade, _ in shoots:
        paint_needles_along_shoot(pts, nlen, dens, shade * 1.04)
    paint_needles_along_shoot(spine, 21.0, 139, 0.88)

    pixels = np.asarray(img, dtype=np.float32) / 255.0
    height = np.asarray(h_img, dtype=np.float32) / 255.0
    rough = np.asarray(r_img, dtype=np.float32) / 255.0
    if snow_laden:
        # Powder bridges dense shelves of needles, with a windward lip.
        # The mask stays inside the bough so it casts the same silhouette.
        def broad(radius):
            return np.asarray(h_img.filter(ImageFilter.GaussianBlur(radius)), dtype=np.float32) / 255

        def drift(count):
            sample = rng.random((count, count), dtype=np.float32)
            patch = Image.fromarray(sample).resize((SIZE, SIZE), Image.Resampling.BICUBIC)
            return np.asarray(patch) - 0.5

        local = broad(5)
        shelf = broad(24)
        lip = np.roll(local, -7, axis=0) - np.roll(local, 7, axis=0)
        grain = drift(124)
        depth = local * 0.58 + shelf * 0.42 + lip * 0.24
        depth += drift(13) * 0.34 + drift(37) * 0.19 + grain * 0.09
        coat = np.clip((depth - 0.34) * 5.8, 0.0, 1.0)
        coat *= coat * (3 - 2 * coat) * pixels[..., 3]
        tint = np.array([0.87, 0.92, 0.99], dtype=np.float32)
        light = (0.73 + depth * 0.35 + grain * 0.14).clip(0.61, 1.0)
        pixels[..., :3] += (tint * light[..., None] - pixels[..., :3]) * coat[..., None]
        height += (np.clip(depth * 0.58 + 0.54, 0, 1) - height) * coat
        rough += (0.89 - rough) * coat

    relief = Image.fromarray(np.rint(height * 255).astype(np.uint8))
    smoothed = relief.filter(ImageFilter.GaussianBlur(radius=0.8))
    return pixels, np.asarray(smoothed, dtype=np.float32) / 255, rough


def build_spray_pbr_mips(pixels, height, roughness, background):
    # The height field is in image axes. Green points up in tangent space.
    gx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * 2.6
    gy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * 2.6
    normals = np.stack((-gx, gy, np.ones_like(gx)), axis=-1)
    normals /= np.linalg.norm(normals, axis=-1, keepdims=True)
    return spray_levels(
        srgb_to_linear(pixels[..., :3]),
        pixels[..., 3],
        normals,
        0.55 + 0.45 * height,
        np.clip(roughness, 0.45, 0.94),
        CUTOFF,
        background,
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    repo_root = Path(__file__).resolve().parents[2]
    parser.add_argument(
        "--output",
        type=Path,
        default=repo_root / "assets" / "kits" / "vegetation",
    )
    parser.add_argument(
        "--qa-png",
        type=Path,
        default=repo_root / "local" / "captures" / "v37_alpine_conifer_spray_qa.png",
    )
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    jobs = []

    green_px, green_h, green_r = draw_needle_spray(seed=370101, snow_laden=False)
    snow_px, snow_h, snow_r = draw_needle_spray(seed=370202, snow_laden=True)

    for stem, px, h, r, bg_lin in (
        ("alpine-conifer-spray", green_px, green_h, green_r, (0.06, 0.13, 0.08)),
        ("alpine-conifer-snow-spray", snow_px, snow_h, snow_r, (0.46, 0.54, 0.52)),
    ):
        levels = build_spray_pbr_mips(px, h, r, bg_lin)
        queue_triplet(jobs, args.output, stem, levels, writer="Survival Lab conifer sprays")
        cov = (px[..., 3] >= CUTOFF).mean()
        print(f"{stem}  {cov:.1%} coverage, {len(levels['Diffuse'])} mip levels")
    batch_encode_raw_mips(jobs)

    qa = Image.new("RGB", (1024, 540), (96, 138, 184))
    g_im = Image.fromarray((np.clip(green_px, 0.0, 1.0) * 255.0).round().astype(np.uint8)).resize((480, 480), Image.Resampling.LANCZOS)
    s_im = Image.fromarray((np.clip(snow_px, 0.0, 1.0) * 255.0).round().astype(np.uint8)).resize((480, 480), Image.Resampling.LANCZOS)
    qa.paste(g_im, (20, 44), g_im)
    qa.paste(s_im, (524, 44), s_im)
    qd = ImageDraw.Draw(qa)
    qd.rectangle([0, 0, 1024, 34], fill=(18, 22, 30))
    qd.text((20, 12), "Conifer sprays    /    exposed and snow-covered", fill=(238, 244, 252))
    args.qa_png.parent.mkdir(parents=True, exist_ok=True)
    qa.save(args.qa_png)
    print(f"[QA PNG] {args.qa_png}")


if __name__ == "__main__":
    main()
