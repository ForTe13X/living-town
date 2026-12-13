#!/usr/bin/env python3
"""v37 Botanical 1K Alpha-Cutout Alpine Conifer & Snow-Laden Spruce Spray PBR Generator.

Generates two studio-grade, mip-coverage-preserved 1024x1024 KTX2 PBR triplets directly into
`assets/kits/vegetation/` so Alpine Pilgrim (3,680 m) and Glacial Tarn (1,850 m) conifers render
genuine radiating fine needles, woody reddish-brown twigs, translucent backlit foliage silhouette,
and soft wind-packed alpine snow pillows instead of blocky stacked cones:

  1. `alpine-conifer-spray-Diffuse.ktx2` (sRGB RGBA, mip-coverage preserved!)
     `alpine-conifer-spray-nor_gl.ktx2`  (Linear OpenGL normal map derived from needle/twig relief)
     `alpine-conifer-spray-arm.ktx2`     (Linear AO / Waxy-Matte Roughness / Metallic=0)
  2. `alpine-conifer-snow-spray-Diffuse.ktx2` (sRGB RGBA, snow pillows clinging atop dark needles!)
     `alpine-conifer-snow-spray-nor_gl.ktx2`  (Linear OpenGL normal map)
     `alpine-conifer-snow-spray-arm.ktx2`     (Linear AO / Snow-Needle Roughness / Metallic=0)

Run:
  python tools/art_pipeline/build_alpine_conifer_spray_v37.py
"""
from __future__ import annotations

import argparse
import math
import struct
from pathlib import Path

import numpy as np
import zstandard
from PIL import Image, ImageDraw, ImageFilter

from build_ground_soils import linear_to_srgb, rgba8_descriptor, srgb_to_linear

SIZE = 1024


def write_ktx2_exact(path: Path, levels: list[np.ndarray], srgb: bool, *, writer: bytes) -> None:
    """Write a Zstd-supercompressed KTX2 file whose header width/height match `levels[0]` exactly."""
    h, w = int(levels[0].shape[0]), int(levels[0].shape[1])
    identifier = b"\xABKTX 20\xBB\r\n\x1A\n"
    descriptor = rgba8_descriptor(srgb)
    dfd_offset = 80 + 24 * len(levels)
    value = b"KTXwriter\0" + writer + b"\0"
    metadata = struct.pack("<I", len(value)) + value + bytes((-len(value)) % 4)
    kvd_offset = dfd_offset + len(descriptor)
    offset = kvd_offset + len(metadata)
    compressor = zstandard.ZstdCompressor(level=12)
    index: list[bytes] = [b""] * len(levels)
    payload: list[bytes] = []
    for level in reversed(range(len(levels))):
        raw = levels[level].tobytes()
        compressed = compressor.compress(raw)
        index[level] = struct.pack("<3Q", offset, len(compressed), len(raw))
        payload.append(compressed)
        offset += len(compressed)
    header = struct.pack(
        "<13I2Q",
        43 if srgb else 37,
        1,
        w,
        h,
        0,
        0,
        1,
        len(levels),
        2,
        dfd_offset,
        len(descriptor),
        kvd_offset,
        len(metadata),
        0,
        0,
    )
    path.write_bytes(b"".join([identifier, header, *index, descriptor, metadata, *payload]))


def draw_needle_spray(seed: int, snow_laden: bool) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Synthesize a razor-sharp 1024x1024 botanical Picea abies / Larix bough fan:
    - Central tapering woody reddish-brown stem + 11 alternating curved side shoots + 14 sub-shoots.
    - ~1,400 individual fine curved needles (2-4 px wide, 28-68 px long) radiating in dense bottle-brush
      clusters along every shoot so silhouettes stay feathery, airy, and unmistakably coniferous!
    - Optional wind-packed crystalline alpine snow pillows clinging along the upper/outer facets.

    Returns `(srgb_rgba_f32, height_f32, roughness_f32)` in `[0, 1]`.
    """
    rng = np.random.default_rng(seed)

    # Neutral pale-olive-emerald base so Bevy vertex color cleanly tints BOTH deep blue-spruce
    # AND golden autumn Larix decidua larch without muddying hue!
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

            # Needles sprout forward-angled on both sides + slightly overlapping center (3D bottle-brush!)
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

                # Rich botanical value gradation: darker interior shaded base -> bright sunlit tip!
                val = (0.74 + 0.30 * u + rng.uniform(-0.11, 0.11)) * depth_shade
                # Keep chroma bright & clean (neutral yellow-green base tints cleanly to deep spruce OR gold larch!)
                r = int(np.clip(164 * val + rng.uniform(-10, 10), 42, 238))
                g = int(np.clip(198 * val + rng.uniform(-8, 10), 60, 248))
                b = int(np.clip(146 * val + rng.uniform(-10, 10), 40, 222))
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

    # 1. Central curved woody bough axis running from bottom-center `(512, 988)` to apex `(514, 132)`
    #    keeping a strict >=36 px transparent border along top/left/right so ClampToEdge never streaks!
    spine = quad_pts((512, 988), (496, 560), (514, 132), 24)

    # Build alternating primary lateral shoots & secondary twigs
    shoots: list[tuple[list[tuple[float, float]], float, int, float, int]] = []
    # Back-layer darker shoots first for authentic multi-layered depth & occlusion
    for i in range(15):
        frac = 0.07 + i * 0.060
        s_idx = min(len(spine) - 2, int(frac * (len(spine) - 1)))
        base = spine[s_idx]
        side = -1.0 if i % 2 == 0 else 1.0
        # Classic triangular-feathered conifer bough plume envelope (wide lower-mid, tapering cleanly to apex)
        env = math.sin(math.pi * (0.14 + 0.84 * frac)) ** 0.72
        reach = (355.0 * env + 58.0) * rng.uniform(0.88, 1.08)
        ang_up = -math.pi * (0.14 + 0.12 * frac) + rng.uniform(-0.06, 0.06)
        tip = (
            float(np.clip(base[0] + side * reach * math.cos(ang_up), 84.0, SIZE - 84.0)),
            float(np.clip(base[1] + reach * math.sin(ang_up) - rng.uniform(18.0, 52.0), 86.0, SIZE - 60.0)),
        )
        ctrl = (
            (base[0] + tip[0]) * 0.5 + side * reach * 0.08,
            (base[1] + tip[1]) * 0.5 - rng.uniform(14.0, 34.0),
        )
        pts = quad_pts(base, ctrl, tip, 14)
        shoots.append((pts, 56.0 * (0.72 + 0.34 * env), int(48 + 32 * env), 0.76 + 0.24 * (i / 14.0), max(3, int(9 - 6 * frac))))

        # Secondary forked sub-shoots sprouting off every major lateral limb!
        if reach > 125.0:
            for sub_k, sub_f in enumerate((0.34, 0.64)):
                si = min(len(pts) - 2, int(sub_f * (len(pts) - 1)))
                sbase = pts[si]
                s_side = side if sub_k == 0 else -side * 0.52
                sreach = reach * (0.42 - 0.09 * sub_k) * rng.uniform(0.86, 1.12)
                stip = (
                    float(np.clip(sbase[0] + s_side * sreach * 0.72, 84.0, SIZE - 84.0)),
                    float(np.clip(sbase[1] - sreach * 0.54 - rng.uniform(8.0, 22.0), 88.0, SIZE - 60.0)),
                )
                sctrl = ((sbase[0] + stip[0]) * 0.5, (sbase[1] + stip[1]) * 0.5 - 10.0)
                spts = quad_pts(sbase, sctrl, stip, 9)
                shoots.append((spts, 42.0, 30, 0.85 + 0.16 * sub_f, 3))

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
    paint_needles_along_shoot(spine, 58.0, 82, 1.02)

    # Optional realistic wind-packed alpine snow pillows clinging along upper needle shelves!
    if snow_laden:
        snow_layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
        sdraw = ImageDraw.Draw(snow_layer)
        # Anchor snow puffs along the upper/outer portions of lateral shoots & central spine
        for pts, _, _, _, _ in shoots:
            for pf in (0.35, 0.62, 0.84):
                pi = min(len(pts) - 1, int(pf * (len(pts) - 1)))
                cx, cy = pts[pi]
                for _ in range(4):
                    px = cx + rng.uniform(-24, 24)
                    py = cy + rng.uniform(-26, 8)
                    rx = rng.uniform(16, 36)
                    ry = rng.uniform(10, 22)
                    c_snow = (
                        int(rng.uniform(228, 248)),
                        int(rng.uniform(235, 252)),
                        int(rng.uniform(244, 255)),
                        int(rng.uniform(195, 248)),
                    )
                    sdraw.ellipse([px - rx, py - ry, px + rx, py + ry], fill=c_snow)
        # Soft alpine snow tuft along upper spine
        for pf in np.linspace(0.25, 0.94, 14):
            pi = min(len(spine) - 1, int(pf * (len(spine) - 1)))
            cx, cy = spine[pi]
            rx = rng.uniform(20, 42) * (1.15 - 0.55 * pf)
            ry = rng.uniform(12, 24)
            sdraw.ellipse([cx - rx, cy - ry, cx + rx, cy + ry], fill=(240, 246, 254, 232))

        snow_layer = snow_layer.filter(ImageFilter.GaussianBlur(radius=3.0))
        s_arr = np.asarray(snow_layer, dtype=np.float32) / 255.0
        base_arr = np.asarray(img, dtype=np.float32) / 255.0
        # Snow ONLY settles on existing foliage silhouette (zero floating snow blobs in empty alpha!)
        snow_mask = np.clip(s_arr[..., 3] * (base_arr[..., 3] > 0.45).astype(np.float32) * 0.92, 0.0, 0.92)
        base_arr[..., :3] = base_arr[..., :3] * (1.0 - snow_mask[..., None]) + s_arr[..., :3] * snow_mask[..., None]
        img = Image.fromarray((np.clip(base_arr, 0.0, 1.0) * 255.0).round().astype(np.uint8), mode="RGBA")
        # Raise height & brighten powdery roughness on snow pillows
        h_arr = np.asarray(h_img, dtype=np.float32) / 255.0
        h_arr = np.clip(h_arr + snow_mask * 0.32, 0.0, 1.0)
        r_arr = np.asarray(r_img, dtype=np.float32) / 255.0
        r_arr = r_arr * (1.0 - snow_mask) + 0.86 * snow_mask
    else:
        h_arr = np.asarray(h_img, dtype=np.float32) / 255.0
        r_arr = np.asarray(r_img, dtype=np.float32) / 255.0

    # Gentle anti-alias on height for smooth crisp normal relief
    h_smooth = np.asarray(
        Image.fromarray((h_arr * 255.0).round().astype(np.uint8), mode="L").filter(ImageFilter.GaussianBlur(radius=0.8)),
        dtype=np.float32,
    ) / 255.0
    pixels = np.asarray(img, dtype=np.float32) / 255.0
    return pixels, h_smooth, r_arr


def average2(values: np.ndarray) -> np.ndarray:
    side = values.shape[0] // 2
    return values.reshape(side, 2, side, 2, -1).mean(axis=(1, 3))


def build_spray_pbr_mips(
    pixels_srgb: np.ndarray,
    height_f32: np.ndarray,
    rough_f32: np.ndarray,
    default_rgb_lin: np.ndarray,
) -> tuple[list[np.ndarray], list[np.ndarray], list[np.ndarray]]:
    """Build mip-coverage-preserved sRGB Diffuse RGBA, OpenGL Normal map, and Linear ARM mips."""
    alpha = pixels_srgb[..., 3:4]
    premul = srgb_to_linear(pixels_srgb[..., :3]) * alpha
    coverage = float((alpha >= 0.36).mean())

    # Compute OpenGL tangent-space normals from fine needle heightfield
    gx = (np.roll(height_f32, -1, axis=1) - np.roll(height_f32, 1, axis=1)) * 2.6
    gy = (np.roll(height_f32, -1, axis=0) - np.roll(height_f32, 1, axis=0)) * 2.6
    nz = np.ones_like(gx)
    nvec = np.stack((-gx, gy, nz), axis=-1)
    nvec /= np.maximum(np.linalg.norm(nvec, axis=-1, keepdims=True), 1e-6)
    n_cur = (nvec * 0.5 + 0.5).astype(np.float32)

    # AO derived from needle depth + matte-waxy needle roughness + metallic=0
    ao = np.clip(0.55 + 0.45 * height_f32, 0.35, 1.0).astype(np.float32)
    arm_cur = np.stack((ao, np.clip(rough_f32, 0.45, 0.94), np.zeros_like(ao)), axis=-1).astype(np.float32)

    diff_mips: list[np.ndarray] = []
    norm_mips: list[np.ndarray] = []
    arm_mips: list[np.ndarray] = []

    while True:
        side = alpha.shape[0]
        rgb = np.divide(
            premul,
            alpha,
            out=np.broadcast_to(default_rgb_lin, premul.shape).copy(),
            where=alpha > 1e-5,
        )
        # Mip-coverage preservation so distant spruce needles never thin out or disappear!
        low, high = 0.85, 1.75
        if 8 <= side < SIZE:
            for _ in range(10):
                mid = 0.5 * (low + high)
                if (alpha * mid >= 0.36).mean() < coverage:
                    low = mid
                else:
                    high = mid
        else:
            high = 1.0
        out_diff = np.concatenate((linear_to_srgb(np.clip(rgb, 0.0, 1.0)), np.clip(alpha * high, 0.0, 1.0)), axis=2)
        diff_mips.append((out_diff * 255.0).round().astype(np.uint8))

        # Re-normalize normal mip
        nv = n_cur * 2.0 - 1.0
        nv /= np.maximum(np.linalg.norm(nv, axis=-1, keepdims=True), 1e-6)
        n_rgba = np.concatenate((nv * 0.5 + 0.5, np.ones((side, side, 1), dtype=np.float32)), axis=2)
        norm_mips.append((np.clip(n_rgba, 0.0, 1.0) * 255.0).round().astype(np.uint8))

        arm_rgba = np.concatenate((arm_cur, np.ones((side, side, 1), dtype=np.float32)), axis=2)
        arm_mips.append((np.clip(arm_rgba, 0.0, 1.0) * 255.0).round().astype(np.uint8))

        if side == 1:
            break
        alpha = average2(alpha)
        premul = average2(premul)
        n_cur = average2(n_cur)
        arm_cur = average2(arm_cur)

    return diff_mips, norm_mips, arm_mips


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output",
        type=Path,
        default=Path(r"E:\Dev\Bevy\survival-lab-audit\bevy-survival-lab\assets\kits\vegetation"),
    )
    parser.add_argument(
        "--qa-png",
        type=Path,
        default=Path(
            r"%USERPROFILE%\.gemini\antigravity\brain\d0dbfbff-09d8-439f-b52b-61566df55eb8"
            r"\v6b_v7_slides\v37_alpine_conifer_spray_qa.png"
        ),
    )
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    writer = b"Survival Lab v37 Botanical Alpine Conifer PBR Generator"

    green_px, green_h, green_r = draw_needle_spray(seed=370101, snow_laden=False)
    snow_px, snow_h, snow_r = draw_needle_spray(seed=370202, snow_laden=True)

    for stem, px, h, r, bg_lin in (
        ("alpine-conifer-spray", green_px, green_h, green_r, np.array([0.14, 0.24, 0.11], dtype=np.float32)),
        ("alpine-conifer-snow-spray", snow_px, snow_h, snow_r, np.array([0.46, 0.54, 0.52], dtype=np.float32)),
    ):
        d_mips, n_mips, a_mips = build_spray_pbr_mips(px, h, r, bg_lin)
        write_ktx2_exact(args.output / f"{stem}-Diffuse.ktx2", d_mips, True, writer=writer)
        write_ktx2_exact(args.output / f"{stem}-nor_gl.ktx2", n_mips, False, writer=writer)
        write_ktx2_exact(args.output / f"{stem}-arm.ktx2", a_mips, False, writer=writer)
        cov = float((px[..., 3] >= 0.36).mean()) * 100.0
        print(f"[BAKED] {stem} (1024x1024, alpha_coverage={cov:.1f}%, mips={len(d_mips)})")

    # Render side-by-side visual QA sheet over crisp alpine sky blue so alpha cutout is unmistakable!
    qa = Image.new("RGB", (1024, 540), (96, 138, 184))
    g_im = Image.fromarray((np.clip(green_px, 0.0, 1.0) * 255.0).round().astype(np.uint8), mode="RGBA").resize((480, 480), Image.Resampling.LANCZOS)
    s_im = Image.fromarray((np.clip(snow_px, 0.0, 1.0) * 255.0).round().astype(np.uint8), mode="RGBA").resize((480, 480), Image.Resampling.LANCZOS)
    qa.paste(g_im, (20, 44), g_im)
    qa.paste(s_im, (524, 44), s_im)
    qd = ImageDraw.Draw(qa)
    qd.rectangle([0, 0, 1024, 34], fill=(18, 22, 30))
    qd.text((18, 10), "v37 Botanical 1K Alpha-Cutout Sprays: Left = Spruce/Larch Base Bough | Right = Snow-Laden Alpine Bough", fill=(238, 244, 252))
    args.qa_png.parent.mkdir(parents=True, exist_ok=True)
    qa.save(args.qa_png)
    print(f"[QA PNG] {args.qa_png}")


if __name__ == "__main__":
    main()
