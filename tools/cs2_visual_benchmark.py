#!/usr/bin/env python3
"""Cities: Skylines II & Real-Estate ArchViz Comparative Metrical QA Scorecard (M1-M8).

Scores both repository PBR/ecology readiness (M1, M2, M7) and rendered PNG captures
(M3 micro-detail Laplacian energy, M4 tiling periodicity, M5 dynamic range & saturation
discipline, M6 void cleanliness) into a reproducible 0-100 JSON + Markdown benchmark.
"""
from __future__ import annotations

import argparse
import json
import math
import re
import struct
import sys
from pathlib import Path
from PIL import Image

REPO = Path(r"E:\Dev\Bevy\survival-lab-audit\bevy-survival-lab")


def measure_m1_pbr_coverage() -> dict:
    """Count Surface-mapped PBR geometry calls vs untextured Batch calls in assembly_view."""
    root = REPO / "crates" / "bevy_client" / "src" / "assembly_view"
    plain_pat = re.compile(r"\.(box_at|oriented_box|prism|tapered|horizontal|face|face_colors)\(")
    pbr_pat = re.compile(
        r"\.(surface_face|projected_surface_face|projected_surface_face_colors|surface_top|surface_box|surface_oriented_box|surface_prism|cut_turf)\("
    )
    plain = 0
    pbr = 0
    for rs in root.rglob("*.rs"):
        txt = rs.read_text(encoding="utf-8", errors="ignore")
        plain += len(plain_pat.findall(txt))
        pbr += len(pbr_pat.findall(txt))
    total = max(1, plain + pbr)
    pct = 100.0 * pbr / total
    score = min(100.0, (pct / 60.0) * 100.0)
    return {
        "pbr_calls": pbr,
        "untextured_calls": plain,
        "pbr_pct": round(pct, 1),
        "score": round(score, 1),
    }


def ktx2_dims(path: Path) -> tuple[int, int] | None:
    try:
        hdr = path.read_bytes()[:48]
        if len(hdr) >= 28 and hdr[:4] == b"\xabKTX":
            w, h = struct.unpack_from("<II", hdr, 20)
            return int(w), int(h)
    except Exception:
        pass
    return None


def measure_m2_texture_resolution() -> dict:
    """Inspect KTX2 surface & shared_pbr resolutions on disk."""
    surf_dir = REPO / "assets" / "kits" / "surfaces"
    shared_dir = REPO / "assets" / "kits" / "shared_pbr"
    bins = {"2048+": 0, "1024": 0, "512": 0, "<=256": 0}
    total = 0
    surf_total = 0
    surf_hd = 0
    for d in (surf_dir, shared_dir):
        if not d.exists():
            continue
        is_surf = d == surf_dir
        for p in d.glob("*.ktx2"):
            dims = ktx2_dims(p)
            if not dims:
                continue
            m = max(dims)
            total += 1
            if is_surf:
                surf_total += 1
                if m >= 1024:
                    surf_hd += 1
            if m >= 2048:
                bins["2048+"] += 1
            elif m >= 1024:
                bins["1024"] += 1
            elif m >= 512:
                bins["512"] += 1
            else:
                bins["<=256"] += 1
    hd_share = (bins["2048+"] + bins["1024"]) / max(1, total)
    surf_hd_share = surf_hd / max(1, surf_total)
    score = min(100.0, hd_share * 100.0 * 1.45)
    return {
        "total_ktx2": total,
        "bins": bins,
        "hd_1k_plus_pct": round(hd_share * 100.0, 1),
        "surfaces_total_ktx2": surf_total,
        "surfaces_1k_plus_pct": round(surf_hd_share * 100.0, 1),
        "score": round(score, 1),
    }


def analyze_image(png: Path) -> dict:
    im = Image.open(png).convert("RGB")
    w, h = im.size
    corner_voids = sum(
        1
        for x, y in [(6, 6), (w - 7, 6), (6, h - 7), (w - 7, h - 7)]
        if sum(im.getpixel((x, y))) < 46
    )

    # Downsample consistently to 480x300 for fast deterministic pure-Python image metrics.
    sw, sh = 480, 300
    small = im.resize((sw, sh), Image.Resampling.BILINEAR)
    raw = list(small.get_flattened_data()) if hasattr(small, "get_flattened_data") else list(small.getdata())
    lumas = [0.2126 * r + 0.7152 * g + 0.0722 * b for r, g, b in raw]
    sats = []
    for r, g, b in raw:
        mx = max(r, g, b)
        mn = min(r, g, b)
        sats.append(0.0 if mx == 0 else (mx - mn) / mx)

    sorted_l = sorted(lumas)
    n = len(sorted_l)
    p5 = sorted_l[int(0.05 * n)]
    p50 = sorted_l[int(0.50 * n)]
    p95 = sorted_l[int(0.95 * n)]
    dyn_range = p95 - p5
    crush_pct = 100.0 * sum(1 for v in lumas if v < 8.0) / n
    clip_pct = 100.0 * sum(1 for v in lumas if v > 248.0) / n
    mean_sat = sum(sats) / n

    # M3: 3x3 Laplacian high-frequency micro-detail energy on central 80% region.
    lap_sum = 0.0
    lap_cnt = 0
    for y in range(int(sh * 0.10), int(sh * 0.90)):
        row = y * sw
        for x in range(int(sw * 0.10), int(sw * 0.90)):
            c = lumas[row + x]
            lap = (
                -4.0 * c
                + lumas[row + x - 1]
                + lumas[row + x + 1]
                + lumas[row - sw + x]
                + lumas[row + sw + x]
            )
            lap_sum += abs(lap)
            lap_cnt += 1
    lap_mean = lap_sum / max(1, lap_cnt)

    # M4: Tiling periodicity proxy (normalized autocorrelation at lag 16, 24, 32 px).
    mid_y = sh // 2
    row_vals = [lumas[mid_y * sw + x] for x in range(40, sw - 40)]
    mu = sum(row_vals) / max(1, len(row_vals))
    centered = [v - mu for v in row_vals]
    var = sum(v * v for v in centered)
    peak_corr = 0.0
    if var > 1e-3:
        for lag in (16, 24, 32, 48):
            num = sum(centered[i] * centered[i + lag] for i in range(len(centered) - lag))
            corr = abs(num / var)
            if corr > peak_corr:
                peak_corr = corr

    # Score M3 (CS2 / ArchViz healthy micro-detail band: 4.5..16.0 mean abs Laplacian).
    m3_score = min(100.0, (lap_mean / 7.5) * 100.0)
    # Score M4 (lower periodicity is better; < 0.25 ideal).
    m4_score = max(0.0, min(100.0, (1.0 - max(0.0, peak_corr - 0.18) * 1.6) * 100.0))
    # Score M5 (dynamic range >= 135, mean_sat in 0.16..0.34, low clip/crush).
    dr_score = min(100.0, (dyn_range / 140.0) * 100.0)
    sat_penalty = 0.0
    if mean_sat < 0.14:
        sat_penalty = (0.14 - mean_sat) * 240.0
    elif mean_sat > 0.36:
        sat_penalty = (mean_sat - 0.36) * 260.0
    clip_penalty = max(0.0, clip_pct - 1.5) * 8.0 + max(0.0, crush_pct - 4.0) * 4.0
    m5_score = max(0.0, min(100.0, dr_score - sat_penalty - clip_penalty))
    m6_score = 100.0 if corner_voids == 0 else max(0.0, 100.0 - corner_voids * 30.0)

    return {
        "file": f"{png.parent.name}/{png.name}",
        "res": f"{w}x{h}",
        "corner_voids": corner_voids,
        "luma_p5": round(p5, 1),
        "luma_p50": round(p50, 1),
        "luma_p95": round(p95, 1),
        "dyn_range": round(dyn_range, 1),
        "crush_pct": round(crush_pct, 2),
        "clip_pct": round(clip_pct, 2),
        "mean_sat": round(mean_sat, 3),
        "laplacian_detail": round(lap_mean, 2),
        "tile_periodicity": round(peak_corr, 3),
        "m3_score": round(m3_score, 1),
        "m4_score": round(m4_score, 1),
        "m5_score": round(m5_score, 1),
        "m6_score": round(m6_score, 1),
    }


def measure_m7_ecology_geology() -> dict:
    """Inspect active biome definitions & terrain/geology capabilities in worldgen."""
    biomes_ron = REPO / "assets" / "worldgen" / "biomes.ron"
    geology_rs = REPO / "crates" / "worldgen" / "src" / "region" / "geology.rs"
    canopy_rs = REPO / "crates" / "bevy_client" / "src" / "assembly_view" / "canopy.rs"
    biome_count = 0
    if biomes_ron.exists():
        biome_count = len(re.findall(r"\bid\s*:", biomes_ron.read_text(encoding="utf-8", errors="ignore")))
    has_geology = geology_rs.exists()
    rendered_species = 2
    if canopy_rs.exists():
        txt = canopy_rs.read_text(encoding="utf-8", errors="ignore")
        for sp in ("Pine", "Spruce", "Maple", "Willow", "Juniper", "AlpineFir", "DesertScrub"):
            if sp in txt:
                rendered_species += 1
    score = min(
        100.0,
        (min(biome_count, 10) / 10.0) * 40.0
        + (min(rendered_species, 8) / 8.0) * 35.0
        + (25.0 if has_geology else 0.0),
    )
    return {
        "biomes_defined": biome_count,
        "geology_module_present": has_geology,
        "rendered_tree_species": rendered_species,
        "score": round(score, 1),
    }


def main():
    ap = argparse.ArgumentParser(description="Score captures on the CS2 & ArchViz M1-M8 benchmark")
    ap.add_argument("images", nargs="+", help="PNG files or directories containing PNGs")
    ap.add_argument("--out-json", type=Path, default=None)
    ap.add_argument("--label", default="benchmark")
    args = ap.parse_args()

    pngs: list[Path] = []
    for raw in args.images:
        p = Path(raw)
        if p.is_dir():
            for sub in sorted(p.rglob("02-later.png")):
                pngs.append(sub)
            if not pngs:
                pngs.extend(sorted(p.rglob("*.png")))
        elif p.exists():
            pngs.append(p)
    if not pngs:
        print("No PNGs found to benchmark.", file=sys.stderr)
        sys.exit(2)

    m1 = measure_m1_pbr_coverage()
    m2 = measure_m2_texture_resolution()
    m7 = measure_m7_ecology_geology()
    per_image = [analyze_image(p) for p in pngs]
    m3_avg = sum(r["m3_score"] for r in per_image) / len(per_image)
    m4_avg = sum(r["m4_score"] for r in per_image) / len(per_image)
    m5_avg = sum(r["m5_score"] for r in per_image) / len(per_image)
    m6_avg = sum(r["m6_score"] for r in per_image) / len(per_image)

    composite = (
        m1["score"] * 0.20
        + m2["score"] * 0.12
        + m3_avg * 0.16
        + m4_avg * 0.10
        + m5_avg * 0.17
        + m6_avg * 0.10
        + m7["score"] * 0.15
    )

    report = {
        "label": args.label,
        "frames_scored": len(per_image),
        "M1_pbr_geometry": m1,
        "M2_texture_res": m2,
        "M3_micro_detail_avg": round(m3_avg, 1),
        "M4_anti_tiling_avg": round(m4_avg, 1),
        "M5_tone_saturation_avg": round(m5_avg, 1),
        "M6_frame_cleanliness_avg": round(m6_avg, 1),
        "M7_geology_ecology": m7,
        "M8_composite_cs2_score": round(composite, 1),
        "per_image": per_image,
    }
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(report, indent=2), encoding="utf-8")

    print(
        f"CS2_BENCH [{args.label}] COMPOSITE={report['M8_composite_cs2_score']}/100 | "
        f"M1(PBR)={m1['pbr_pct']}%({m1['score']}) "
        f"M2(Tex1K+)={m2['hd_1k_plus_pct']}%({m2['score']}) "
        f"M3(Detail)={report['M3_micro_detail_avg']} "
        f"M4(AntiTile)={report['M4_anti_tiling_avg']} "
        f"M5(ToneSat)={report['M5_tone_saturation_avg']} "
        f"M6(Clean)={report['M6_frame_cleanliness_avg']} "
        f"M7(GeoEco)={m7['score']}"
    )
    for r in per_image:
        print(
            f"  {r['file']:<34} DR={r['dyn_range']:5.1f} sat={r['mean_sat']:.3f} "
            f"lap={r['laplacian_detail']:5.2f} tile={r['tile_periodicity']:.3f} "
            f"clip={r['clip_pct']:.1f}% crush={r['crush_pct']:.1f}% void={r['corner_voids']}"
        )


if __name__ == "__main__":
    main()
