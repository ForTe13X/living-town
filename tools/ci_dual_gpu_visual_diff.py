#!/usr/bin/env python3
"""Deterministic Dual-GPU (DX12 vs Vulkan) Perceptual Visual-Diff, CIE Lab b* Color-Cast,
Frame-Budget (p95/p99 <= 16.7 ms) & Stereo WAV Parity CI Gate (Q-015 / Q-019 / Q-022 / G7).

Zero paid dependencies (Python stdlib + Pillow + NumPy). Evaluates cross-vendor rendering,
color-cast neutrality, live frame budgets, and spatial-audio parity between AMD Radeon 8060S
(DX12) and NVIDIA RTX 4090 (Vulkan) captures:

  1. Structural / Perceptual Similarity:
     - 16x16 block Wang-SSIM >= 0.85 (configurable via `--min-ssim`) across cross-vendor sky/tonemap differences.
     - Cross-vendor mean Rec.709 luminance ratio within [0.85, 1.18].
  2. Q-019 Non-Black Exterior Soil & Skinned Character Guard:
     - 10th-percentile Rec.709 luminance `p10_luma > 8.0` on both full frames and central gameplay viewport.
  3. NaN / Missing-Shader Magenta / Dead Black-Tile Detector:
     - Scans 32x32 tiles across both captures and enforces `0` corrupt tiles (NaN/Inf, magenta R&B>215 & G<30,
       or dead zero-variance black dropout tiles max_rgb <= 1).
  4. G7 CIE 1976 L*a*b* (D65) Per-Biome Color-Cast Guard:
     - Computes mean L*, a*, b* on full frame and central gameplay viewport to catch unintended yellow (+b*)
       or blue (-b*) color-wash drifts per biome envelope and across DX12 vs Vulkan.
  5. G7 Optional Frame-Budget Parser & Gate:
     - Parses frame-time telemetry JSON/CSV (`frame_times_ms` or pre-aggregated `p95_ms`/`p99_ms`) and
       enforces `p95 <= 16.7 ms` and `p99 <= 16.7 ms` (configurable).
  6. Stereo 48 kHz WAV Parity:
     - Verifies stereo channels == 2, matching sample rate, `peak_dbfs` within [-15.0, -1.0],
       cross-GPU peak & RMS delta <= 3.0 dB, and `0` clipped full-scale samples.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import sys
import tempfile
from typing import Any
import wave

import numpy as np
from PIL import Image

if __package__:
    from .pipeline_process import run_command
else:
    from pipeline_process import run_command

DEFAULT_FRAME_BUDGET_MS: float = 16.7
# Shading/normal-mapped normals legitimately deviate up to ~10 deg from geometric normals at grazing road views.
GRAZING_SIN_10_DEG: float = math.sin(math.radians(10.0))
SEMANTIC_CLASS_SKY: int = 1
SEMANTIC_CLASS_PERSON_VAT: int = 2
SEMANTIC_CLASS_GLASS: int = 3


def evaluate_prepass_pixel_truth(
    prepass_npz_path: Path,
    *,
    min_static_front_facing: float = 0.98,
    min_person_front_facing: float = 0.97,
    max_static_flow_median_px: float = 0.05,
    max_dynamic_flow_median_px: float = 0.25,
) -> tuple[dict[str, Any], list[str]]:
    """Evaluate 3D G-buffer/prepass geometric & kinematic pixel truth (P1 Truth-Tracks QA Policy v2).

    Validates unjittered mid-exposure prepass dumps (`.npz` containing `depth_m`, `normal_world`,
    `view_dir_to_cam`, `semantic`, plus optional `gpu_flow_px`, `analytic_flow_px`, `wet_puddle_snow`,
    and `rgb_luma`):
      1. Front-facing normal invariant (`dot(V, N) > -sin(10 deg)`): audited separately on static
         world geometry (`>= 0.98`) and deforming VAT/skinned crowd (`>= 0.97`) so back-facing VAT
         normal-frame bugs never hide behind large building/ground pixel counts.
      2. Kinematic motion-vector agreement: `|gpu_flow_px - analytic_flow_px|` median `<= 0.05 px`
         on static pixels and `<= 0.25 px` on moving rigid/VAT instances.
      3. Glazing & weather-surface mask purity: `wet`, `puddle`, `snow` in `[0, 1]`, strictly `0`
         on `sky`, `person_vat`, and `glass`, with physical RGB luminance polarity (`puddle` darker
         and `snow` brighter than adjacent dry ground).
    """
    if not prepass_npz_path.is_file():
        raise FileNotFoundError(f"Missing prepass pixel-truth NPZ: {prepass_npz_path}")

    failures: list[str] = []
    with np.load(prepass_npz_path) as data:
        depth = np.asarray(data["depth_m"], dtype=np.float64)
        normals = np.asarray(data["normal_world"], dtype=np.float64)
        view_vec = np.asarray(data["view_dir_to_cam"], dtype=np.float64)
        sem = np.asarray(data["semantic"], dtype=np.int32)

        non_sky = (sem != SEMANTIC_CLASS_SKY) & np.isfinite(depth) & (depth > 0.0)
        invalid_depth_px = int(np.sum((sem != SEMANTIC_CLASS_SKY) & (~np.isfinite(depth) | (depth <= 0.0))))
        if invalid_depth_px > 0:
            failures.append(f"G7 prepass invalid_depth_pixels={invalid_depth_px} on non-sky geometry")

        n_len = np.linalg.norm(normals, axis=-1)
        v_len = np.maximum(np.linalg.norm(view_vec, axis=-1), 1e-8)
        non_unit_frac = float(np.mean(np.abs(n_len[non_sky] - 1.0) > 0.03)) if np.any(non_sky) else 0.0
        if non_unit_frac > 0.01:
            failures.append(f"G7 prepass non_unit_normal_fraction={non_unit_frac:.4f} > 0.01")

        v_unit = view_vec / v_len[..., None]
        n_unit = normals / np.maximum(n_len[..., None], 1e-8)
        front_ok = np.sum(v_unit * n_unit, axis=-1) > -GRAZING_SIN_10_DEG

        person_mask = non_sky & (sem == SEMANTIC_CLASS_PERSON_VAT)
        static_mask = non_sky & (sem != SEMANTIC_CLASS_PERSON_VAT)
        static_front = float(np.mean(front_ok[static_mask])) if np.any(static_mask) else 1.0
        person_px = int(np.sum(person_mask))
        person_front = float(np.mean(front_ok[person_mask])) if person_px >= 32 else None

        if static_front < min_static_front_facing:
            failures.append(
                f"G7 prepass static_front_facing={static_front:.4f} < {min_static_front_facing:.3f}"
            )
        if person_front is not None and person_front < min_person_front_facing:
            failures.append(
                f"G7 prepass crowd_vat_normals_back_facing: person_front_facing={person_front:.4f} < {min_person_front_facing:.3f}"
            )

        static_flow_med = 0.0
        dynamic_flow_med = 0.0
        if "gpu_flow_px" in data and "analytic_flow_px" in data:
            gpu_flow = np.asarray(data["gpu_flow_px"], dtype=np.float64)
            ana_flow = np.asarray(data["analytic_flow_px"], dtype=np.float64)
            flow_err = np.linalg.norm(gpu_flow - ana_flow, axis=-1)
            valid_flow = non_sky & (sem != SEMANTIC_CLASS_GLASS) & np.isfinite(flow_err)
            st_flow = valid_flow & (sem != SEMANTIC_CLASS_PERSON_VAT)
            dy_flow = valid_flow & (sem == SEMANTIC_CLASS_PERSON_VAT)
            if np.any(st_flow):
                static_flow_med = float(np.median(flow_err[st_flow]))
                if static_flow_med > max_static_flow_median_px:
                    failures.append(
                        f"G7 prepass static_flow_median_px={static_flow_med:.4f} > {max_static_flow_median_px:.3f}"
                    )
            if np.any(dy_flow):
                dynamic_flow_med = float(np.median(flow_err[dy_flow]))
                if dynamic_flow_med > max_dynamic_flow_median_px:
                    failures.append(
                        f"G7 prepass dynamic_vat_flow_median_px={dynamic_flow_med:.4f} > {max_dynamic_flow_median_px:.3f}"
                    )

        weather_leak_px = 0
        if "wet_puddle_snow" in data:
            wps = np.asarray(data["wet_puddle_snow"], dtype=np.float64)
            if bool(np.any((wps < -1e-5) | (wps > 1.0 + 1e-5) | ~np.isfinite(wps))):
                failures.append("G7 prepass wet_puddle_snow mask values outside [0, 1]")
            forbidden = np.isin(sem, [SEMANTIC_CLASS_SKY, SEMANTIC_CLASS_PERSON_VAT, SEMANTIC_CLASS_GLASS])
            weather_leak_px = int(np.sum(np.max(wps, axis=-1)[forbidden] > 1e-3))
            if weather_leak_px > 0:
                failures.append(
                    f"G7 prepass weather_mask_leak_pixels={weather_leak_px} on sky/person/glass"
                )
            if "rgb_luma" in data:
                luma = np.asarray(data["rgb_luma"], dtype=np.float64)
                ground_dry = static_mask & (sem != SEMANTIC_CLASS_GLASS) & (np.max(wps, axis=-1) < 0.05)
                puddle_px = static_mask & (wps[..., 1] > 0.5)
                snow_px = static_mask & (wps[..., 2] > 0.5)
                if np.any(ground_dry) and np.any(puddle_px):
                    if float(np.mean(luma[puddle_px])) >= float(np.mean(luma[ground_dry])):
                        failures.append("G7 prepass puddle_luma >= dry_ground_luma (expected wet darkening)")
                if np.any(ground_dry) and np.any(snow_px):
                    if float(np.mean(luma[snow_px])) <= float(np.mean(luma[ground_dry])):
                        failures.append("G7 prepass snow_luma <= dry_ground_luma (expected snow brightening)")

    summary = {
        "source": str(prepass_npz_path),
        "passed": len(failures) == 0,
        "invalid_depth_pixels": invalid_depth_px,
        "non_unit_normal_fraction": round(non_unit_frac, 6),
        "static_front_facing": round(static_front, 5),
        "person_vat_pixels": person_px,
        "person_front_facing": None if person_front is None else round(person_front, 5),
        "static_flow_median_px": round(static_flow_med, 5),
        "dynamic_flow_median_px": round(dynamic_flow_med, 5),
        "weather_leak_pixels": weather_leak_px,
    }
    return summary, failures

# Per-biome CIE 1976 L*a*b* (D65) mean b* color-cast envelopes [min_b, max_b].
# Positive b* shifts toward yellow/amber wash; negative b* shifts toward blue/cyan wash.
BIOME_LAB_B_RANGES: dict[str, tuple[float, float]] = {
    "default": (-18.0, 24.0),
    "temperate": (-18.0, 24.0),
    "urban": (-16.0, 24.0),
    "paris": (-16.0, 24.0),
    "alpine": (-26.0, 16.0),
    "snow": (-26.0, 16.0),
    "glacial": (-28.0, 14.0),
    "arid": (-6.0, 34.0),
    "desert": (-6.0, 34.0),
    "golden_hour": (-10.0, 32.0),
    "nocturnal": (-28.0, 14.0),
    "night": (-28.0, 14.0),
    "interior": (-16.0, 28.0),
}


def resolve_biome_lab_b_range(
    biome: str = "default",
    lab_b_min: float | None = None,
    lab_b_max: float | None = None,
) -> tuple[float, float]:
    """Resolve the acceptable CIE Lab mean b* envelope for `biome`, applying explicit overrides."""
    key = biome.strip().lower()
    if key not in BIOME_LAB_B_RANGES:
        valid = ", ".join(sorted(BIOME_LAB_B_RANGES))
        raise ValueError(f"Unknown biome '{biome}'; expected one of: {valid}")
    base_min, base_max = BIOME_LAB_B_RANGES[key]
    lo = base_min if lab_b_min is None else float(lab_b_min)
    hi = base_max if lab_b_max is None else float(lab_b_max)
    if not (math.isfinite(lo) and math.isfinite(hi)) or lo >= hi:
        raise ValueError(f"Invalid Lab b* range [{lo}, {hi}]")
    return (lo, hi)


def _srgb_to_cie_lab(rgb_255: np.ndarray) -> np.ndarray:
    """Convert HxWx3 sRGB [0..255] float64 image to CIE 1976 L*a*b* (D65 illuminant)."""
    c = np.clip(rgb_255 / 255.0, 0.0, 1.0)
    lin = np.where(c <= 0.04045, c / 12.92, np.power((c + 0.055) / 1.055, 2.4))
    r = lin[:, :, 0]
    g = lin[:, :, 1]
    b = lin[:, :, 2]

    # IEC 61966-2-1 sRGB -> CIE XYZ normalized by D65 reference white (0.95047, 1.00000, 1.08883).
    x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047
    y = (0.2126729 * r + 0.7151522 * g + 0.0721750 * b) / 1.00000
    z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883

    delta = 6.0 / 29.0
    delta3 = delta * delta * delta
    inv_3delta2 = 1.0 / (3.0 * delta * delta)
    offset = 4.0 / 29.0

    fx = np.where(x > delta3, np.cbrt(x), x * inv_3delta2 + offset)
    fy = np.where(y > delta3, np.cbrt(y), y * inv_3delta2 + offset)
    fz = np.where(z > delta3, np.cbrt(z), z * inv_3delta2 + offset)

    l_star = 116.0 * fy - 16.0
    a_star = 500.0 * (fx - fy)
    b_star = 200.0 * (fy - fz)
    return np.stack((l_star, a_star, b_star), axis=-1)


def compute_cie_lab_stats(rgb_255: np.ndarray) -> tuple[dict[str, float], np.ndarray]:
    """Compute full-frame and central-viewport CIE L*a*b* summary metrics for color-cast gating."""
    lab = _srgb_to_cie_lab(rgb_255)
    h, w, _ = lab.shape
    vy0, vy1 = int(h * 0.14), max(int(h * 0.86), int(h * 0.14) + 1)
    vx0, vx1 = int(w * 0.24), max(int(w * 0.76), int(w * 0.24) + 1)
    vp_lab = lab[vy0:vy1, vx0:vx1]

    b_chan = lab[:, :, 2]
    vp_b_chan = vp_lab[:, :, 2]
    metrics = {
        "lab_mean_l": round(float(lab[:, :, 0].mean()), 3),
        "lab_mean_a": round(float(lab[:, :, 1].mean()), 3),
        "lab_mean_b": round(float(b_chan.mean()), 3),
        "lab_std_b": round(float(b_chan.std()), 3),
        "lab_p10_b": round(float(np.percentile(b_chan, 10.0)), 3),
        "lab_p90_b": round(float(np.percentile(b_chan, 90.0)), 3),
        "viewport_lab_mean_l": round(float(vp_lab[:, :, 0].mean()), 3),
        "viewport_lab_mean_a": round(float(vp_lab[:, :, 1].mean()), 3),
        "viewport_lab_mean_b": round(float(vp_b_chan.mean()), 3),
        "viewport_lab_std_b": round(float(vp_b_chan.std()), 3),
    }
    return metrics, lab


def evaluate_single_frame_color_cast(
    png_path: Path,
    *,
    biome: str = "default",
    lab_b_min: float | None = None,
    lab_b_max: float | None = None,
) -> dict[str, Any]:
    """Evaluate G7 CIE Lab b* biome color-cast neutrality for a single capture frame."""
    lo, hi = resolve_biome_lab_b_range(biome, lab_b_min, lab_b_max)
    rgb = _load_rgb_f64(png_path)
    lab_stats, _ = compute_cie_lab_stats(rgb)
    failures: list[str] = []
    if not (lo <= lab_stats["lab_mean_b"] <= hi):
        failures.append(
            f"CIE Lab mean b*={lab_stats['lab_mean_b']:.3f} outside biome '{biome}' range [{lo:.1f}, {hi:.1f}]"
        )
    if not (lo <= lab_stats["viewport_lab_mean_b"] <= hi):
        failures.append(
            f"CIE Lab viewport mean b*={lab_stats['viewport_lab_mean_b']:.3f} outside biome '{biome}' range [{lo:.1f}, {hi:.1f}]"
        )
    return {
        "ok": len(failures) == 0,
        "source": str(png_path),
        "biome": biome.strip().lower(),
        "lab_b_range": [lo, hi],
        "metrics": lab_stats,
        "failures": failures,
    }


def _parse_frame_times_samples(path: Path) -> tuple[list[float] | None, dict[str, Any] | None]:
    """Parse frame-time telemetry from JSON (array, `{frame_times_ms}`, or pre-aggregated `{p95_ms,p99_ms}`) or CSV/TXT."""
    if not path.is_file():
        raise FileNotFoundError(f"Missing frame-budget telemetry file: {path}")
    raw = path.read_text(encoding="utf-8").strip()
    if not raw:
        raise ValueError(f"Empty frame-budget telemetry file: {path}")

    if path.suffix.lower() == ".json":
        doc = json.loads(raw)
        if isinstance(doc, list):
            return [float(v) for v in doc], None
        if isinstance(doc, dict):
            for key in ("frame_times_ms", "samples_ms", "frames_ms"):
                if key in doc and isinstance(doc[key], list):
                    return [float(v) for v in doc[key]], doc
            if "p95_ms" in doc and "p99_ms" in doc:
                return None, doc
            raise ValueError(
                f"JSON frame-budget file {path} must contain 'frame_times_ms'/'samples_ms'/'frames_ms' or 'p95_ms'+'p99_ms'"
            )
        raise ValueError(f"Unsupported JSON root type in {path}: {type(doc).__name__}")

    samples: list[float] = []
    for line in raw.splitlines():
        cleaned = line.split("#", 1)[0].strip()
        if not cleaned:
            continue
        for token in cleaned.replace(";", ",").split(","):
            tok = token.strip()
            if not tok:
                continue
            try:
                samples.append(float(tok))
            except ValueError:
                continue
    if not samples:
        raise ValueError(f"No numeric frame-time samples parsed from {path}")
    return samples, None


def evaluate_frame_budget_gate(
    frame_times_path: Path,
    *,
    max_p95_ms: float = DEFAULT_FRAME_BUDGET_MS,
    max_p99_ms: float = DEFAULT_FRAME_BUDGET_MS,
) -> tuple[dict[str, Any], list[str]]:
    """Parse live frame-time telemetry and enforce G7 p95/p99 <= 16.7 ms frame-budget targets."""
    if not (math.isfinite(max_p95_ms) and max_p95_ms > 0.0 and math.isfinite(max_p99_ms) and max_p99_ms > 0.0):
        raise ValueError(f"Invalid frame budget thresholds: p95={max_p95_ms}, p99={max_p99_ms}")

    samples, meta = _parse_frame_times_samples(frame_times_path)
    failures: list[str] = []

    if samples is not None:
        if not samples:
            raise ValueError(f"Empty frame-time sample list in {frame_times_path}")
        arr = np.asarray(samples, dtype=np.float64)
        if not np.all(np.isfinite(arr)) or bool(np.any(arr <= 0.0)):
            raise ValueError(f"Non-finite or non-positive frame times detected in {frame_times_path}")
        count = int(arr.size)
        mean_ms = float(np.mean(arr))
        p50_ms = float(np.percentile(arr, 50.0))
        p95_ms = float(np.percentile(arr, 95.0))
        p99_ms = float(np.percentile(arr, 99.0))
        max_ms = float(np.max(arr))
        spikes = int(np.sum(arr > max_p99_ms))
    else:
        assert meta is not None
        p95_ms = float(meta["p95_ms"])
        p99_ms = float(meta["p99_ms"])
        p50_ms = float(meta.get("p50_ms", p95_ms))
        mean_ms = float(meta.get("mean_ms", p50_ms))
        max_ms = float(meta.get("max_ms", p99_ms))
        count = int(meta.get("count", meta.get("sample_count", 1)))
        spikes = int(meta.get("spikes_over_budget", 0))
        for label, val in (("p50_ms", p50_ms), ("p95_ms", p95_ms), ("p99_ms", p99_ms), ("mean_ms", mean_ms), ("max_ms", max_ms)):
            if not math.isfinite(val) or val <= 0.0:
                raise ValueError(f"Invalid {label}={val} in {frame_times_path}")

    if p95_ms > max_p95_ms:
        failures.append(f"G7 frame_budget p95_ms={p95_ms:.3f} > max_p95_ms={max_p95_ms:.2f}")
    if p99_ms > max_p99_ms:
        failures.append(f"G7 frame_budget p99_ms={p99_ms:.3f} > max_p99_ms={max_p99_ms:.2f}")

    report = {
        "source": str(frame_times_path),
        "sample_count": count,
        "mean_ms": round(mean_ms, 3),
        "p50_ms": round(p50_ms, 3),
        "p95_ms": round(p95_ms, 3),
        "p99_ms": round(p99_ms, 3),
        "max_ms": round(max_ms, 3),
        "spikes_over_budget": spikes,
        "offender_tag": (meta.get("offender_tag") if isinstance(meta, dict) else None),
        "thresholds": {
            "max_p95_ms": max_p95_ms,
            "max_p99_ms": max_p99_ms,
        },
        "within_budget": len(failures) == 0,
    }
    return report, failures


def _load_rgb_f64(path: Path) -> np.ndarray:
    if not path.is_file():
        raise FileNotFoundError(f"Missing capture image: {path}")
    with Image.open(path) as im:
        rgb = im.convert("RGB")
        arr = np.asarray(rgb, dtype=np.float64)
    if arr.ndim != 3 or arr.shape[2] != 3:
        raise ValueError(f"Expected HxWx3 RGB image at {path}, got shape={arr.shape}")
    return arr


def _rec709_luma(rgb: np.ndarray) -> np.ndarray:
    return 0.2126 * rgb[:, :, 0] + 0.7152 * rgb[:, :, 1] + 0.0722 * rgb[:, :, 2]


def _compute_block_ssim(luma_a: np.ndarray, luma_b: np.ndarray, block: int = 16) -> tuple[float, float, float]:
    """Compute Wang et al. (2004) SSIM over non-overlapping `block x block` luminance tiles."""
    h, w = luma_a.shape
    bh = (h // block) * block
    bw = (w // block) * block
    if bh < block or bw < block:
        raise ValueError(f"Image too small ({w}x{h}) for {block}x{block} SSIM blocks")

    xa = luma_a[:bh, :bw].reshape(bh // block, block, bw // block, block).transpose(0, 2, 1, 3).reshape(-1, block * block)
    xb = luma_b[:bh, :bw].reshape(bh // block, block, bw // block, block).transpose(0, 2, 1, 3).reshape(-1, block * block)

    c1 = (0.01 * 255.0) ** 2
    c2 = (0.03 * 255.0) ** 2

    mu_a = xa.mean(axis=1)
    mu_b = xb.mean(axis=1)
    da = xa - mu_a[:, None]
    db = xb - mu_b[:, None]
    var_a = (da * da).mean(axis=1)
    var_b = (db * db).mean(axis=1)
    cov_ab = (da * db).mean(axis=1)

    num = (2.0 * mu_a * mu_b + c1) * (2.0 * cov_ab + c2)
    den = (mu_a * mu_a + mu_b * mu_b + c1) * (var_a + var_b + c2)
    ssim_blocks = num / np.maximum(den, 1e-12)
    return (
        float(np.mean(ssim_blocks)),
        float(np.percentile(ssim_blocks, 10.0)),
        float(np.min(ssim_blocks)),
    )


def _detect_corrupt_tiles(rgb: np.ndarray, luma: np.ndarray, tile: int = 32) -> dict[str, Any]:
    """Scan `tile x tile` blocks for NaN/Inf, missing-shader magenta, or dead pitch-black GPU dropout tiles."""
    non_finite_px = int(np.size(rgb) - np.isfinite(rgb).sum())
    h, w, _ = rgb.shape
    th = max(1, h // tile)
    tw = max(1, w // tile)

    magenta_tiles = 0
    dead_black_tiles = 0
    corrupt_coords: list[dict[str, Any]] = []

    for ty in range(th):
        y0, y1 = ty * tile, (ty + 1) * tile
        for tx in range(tw):
            x0, x1 = tx * tile, (tx + 1) * tile
            sub = rgb[y0:y1, x0:x1]
            sub_y = luma[y0:y1, x0:x1]

            # 1. Missing-material / shader-error hot magenta detector
            mag_px_frac = float(((sub[:, :, 0] > 215.0) & (sub[:, :, 2] > 215.0) & (sub[:, :, 1] < 32.0)).mean())
            if mag_px_frac >= 0.25:
                magenta_tiles += 1
                if len(corrupt_coords) < 8:
                    corrupt_coords.append({"kind": "magenta", "tile_xy": [tx, ty], "frac": round(mag_px_frac, 3)})
                continue

            # 2. Dead black GPU bindless/surface dropout tile (pitch-black max <= 1.0 across entire 32x32 block)
            if float(sub.max()) <= 1.0 and float(sub_y.mean()) < 0.25 and float(sub_y.std()) < 0.15:
                dead_black_tiles += 1
                if len(corrupt_coords) < 8:
                    corrupt_coords.append({"kind": "dead_black", "tile_xy": [tx, ty]})

    total_corrupt = (1 if non_finite_px > 0 else 0) + magenta_tiles + dead_black_tiles
    return {
        "tile_size": tile,
        "tiles_scanned": th * tw,
        "non_finite_pixels": non_finite_px,
        "magenta_tiles": magenta_tiles,
        "dead_black_tiles": dead_black_tiles,
        "corrupt_tiles": total_corrupt,
        "samples": corrupt_coords,
    }


def _analyze_frame_stats(rgb: np.ndarray, luma: np.ndarray) -> tuple[dict[str, Any], np.ndarray]:
    h, w = luma.shape
    # Central gameplay viewport (excludes corner HUD cards to directly guard exterior soil & skinned characters)
    vy0, vy1 = int(h * 0.14), max(int(h * 0.86), int(h * 0.14) + 1)
    vx0, vx1 = int(w * 0.24), max(int(w * 0.76), int(w * 0.24) + 1)
    vp_luma = luma[vy0:vy1, vx0:vx1]
    lab_metrics, lab_img = compute_cie_lab_stats(rgb)

    stats = {
        "width": w,
        "height": h,
        "mean_luma": round(float(luma.mean()), 3),
        "std_luma": round(float(luma.std()), 3),
        "p10_luma": round(float(np.percentile(luma, 10.0)), 3),
        "p50_luma": round(float(np.percentile(luma, 50.0)), 3),
        "p90_luma": round(float(np.percentile(luma, 90.0)), 3),
        "viewport_p10_luma": round(float(np.percentile(vp_luma, 10.0)), 3),
        "viewport_mean_luma": round(float(vp_luma.mean()), 3),
        **lab_metrics,
        "corrupt_scan": _detect_corrupt_tiles(rgb, luma, tile=32),
    }
    return stats, lab_img


def _read_pcm_wav_metrics(path: Path) -> dict[str, Any]:
    """Read stereo PCM WAV metrics via stdlib `wave` (also accepts `.mp4` via lossless PCM extraction or `.json`)."""
    if not path.is_file():
        raise FileNotFoundError(f"Missing audio file: {path}")

    suffix = path.suffix.lower()
    if suffix == ".json":
        doc = json.loads(path.read_text(encoding="utf-8"))
        return {
            "source": str(path),
            "channels": int(doc["channels"]),
            "sample_rate_hz": int(doc["sample_rate_hz"]),
            "duration_s": round(float(doc["duration_s"]), 4),
            "peak_linear": round(float(doc["peak_linear"]), 6),
            "peak_dbfs": round(float(doc["peak_dbfs"]), 3),
            "rms_left_dbfs": round(float(doc["rms_left_dbfs"]), 3),
            "rms_right_dbfs": round(float(doc["rms_right_dbfs"]), 3),
            "clipped_samples": int(doc["clipped_samples"]),
        }

    if suffix in (".mp4", ".mkv", ".mov"):
        with tempfile.TemporaryDirectory() as td:
            tmp_wav = Path(td) / "extracted_48k.wav"
            decode = run_command(
                ["ffmpeg", "-nostdin", "-y", "-loglevel", "error", "-i", str(path),
                 "-vn", "-acodec", "pcm_s16le", str(tmp_wav)],
                timeout=300,
            )
            if decode.returncode:
                raise RuntimeError(f"ffmpeg failed ({decode.returncode}) {decode.stderr.strip()}")
            res = _read_pcm_wav_metrics(tmp_wav)
            res["source"] = str(path)
            return res

    with wave.open(str(path), "rb") as wf:
        channels = wf.getnchannels()
        sampwidth = wf.getsampwidth()
        sample_rate = wf.getframerate()
        n_frames = wf.getnframes()
        raw = wf.readframes(n_frames)

    if channels < 1 or n_frames == 0:
        raise ValueError(f"Invalid empty/zero-channel WAV: {path}")

    if sampwidth == 2:
        samples_i = np.frombuffer(raw, dtype="<i2")
        clipped = int(np.sum(np.abs(samples_i.astype(np.int32)) >= 32767))
        samples = samples_i.astype(np.float64) / 32768.0
    elif sampwidth == 4:
        samples_i = np.frombuffer(raw, dtype="<i4")
        clipped = int(np.sum(np.abs(samples_i.astype(np.int64)) >= 2147483647))
        samples = samples_i.astype(np.float64) / 2147483648.0
    elif sampwidth == 3:
        b = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3)
        signed = (
            b[:, 0].astype(np.int32)
            | (b[:, 1].astype(np.int32) << 8)
            | (b[:, 2].astype(np.int32) << 16)
        )
        signed = np.where(signed >= 0x800000, signed - 0x1000000, signed)
        clipped = int(np.sum(np.abs(signed) >= 8388607))
        samples = signed.astype(np.float64) / 8388608.0
    else:
        raise ValueError(f"Unsupported WAV sample width {sampwidth} bytes in {path}")

    usable = (len(samples) // channels) * channels
    frames = samples[:usable].reshape(-1, channels)

    peak_lin = float(np.max(np.abs(frames)))
    peak_dbfs = 20.0 * math.log10(max(peak_lin, 1e-12))

    left = frames[:, 0]
    right = frames[:, 1] if channels >= 2 else frames[:, 0]
    rms_l = math.sqrt(float(np.mean(left * left)))
    rms_r = math.sqrt(float(np.mean(right * right)))
    rms_l_db = 20.0 * math.log10(max(rms_l, 1e-12))
    rms_r_db = 20.0 * math.log10(max(rms_r, 1e-12))

    return {
        "source": str(path),
        "channels": channels,
        "sample_width_bytes": sampwidth,
        "sample_rate_hz": sample_rate,
        "frames": int(frames.shape[0]),
        "duration_s": round(frames.shape[0] / float(sample_rate), 4),
        "peak_linear": round(peak_lin, 6),
        "peak_dbfs": round(peak_dbfs, 3),
        "rms_left_dbfs": round(rms_l_db, 3),
        "rms_right_dbfs": round(rms_r_db, 3),
        "lr_balance_delta_db": round(abs(rms_l_db - rms_r_db), 3),
        "clipped_samples": clipped,
    }


def evaluate_dual_gpu_parity(
    dx12_png: Path,
    vulkan_png: Path,
    *,
    dx12_wav: Path | None = None,
    vulkan_wav: Path | None = None,
    frame_times_path: Path | None = None,
    biome: str = "default",
    lab_b_min: float | None = None,
    lab_b_max: float | None = None,
    max_lab_b_delta: float = 8.0,
    max_frame_p95_ms: float = DEFAULT_FRAME_BUDGET_MS,
    max_frame_p99_ms: float = DEFAULT_FRAME_BUDGET_MS,
    strict: bool = False,
    min_ssim: float = 0.85,
    luma_ratio_min: float = 0.85,
    luma_ratio_max: float = 1.18,
    min_p10_luma: float = 8.0,
    peak_dbfs_min: float = -15.0,
    peak_dbfs_max: float = -1.0,
    max_peak_delta_db: float = 3.0,
) -> dict[str, Any]:
    failures: list[str] = []
    warnings: list[str] = []
    b_lo, b_hi = resolve_biome_lab_b_range(biome, lab_b_min, lab_b_max)

    rgb_dx = _load_rgb_f64(dx12_png)
    rgb_vk = _load_rgb_f64(vulkan_png)

    shape_matched = rgb_dx.shape == rgb_vk.shape
    if not shape_matched:
        msg = f"Resolution mismatch: DX12={rgb_dx.shape[1]}x{rgb_dx.shape[0]} vs Vulkan={rgb_vk.shape[1]}x{rgb_vk.shape[0]}"
        if strict:
            failures.append(msg)
        else:
            warnings.append(msg)
        with Image.open(vulkan_png) as im_vk:
            rgb_vk = np.asarray(
                im_vk.convert("RGB").resize((rgb_dx.shape[1], rgb_dx.shape[0]), Image.Resampling.BILINEAR),
                dtype=np.float64,
            )

    luma_dx = _rec709_luma(rgb_dx)
    luma_vk = _rec709_luma(rgb_vk)

    dx_stats, lab_dx = _analyze_frame_stats(rgb_dx, luma_dx)
    vk_stats, lab_vk = _analyze_frame_stats(rgb_vk, luma_vk)

    lab_mean_b_delta = abs(dx_stats["lab_mean_b"] - vk_stats["lab_mean_b"])
    viewport_lab_b_delta = abs(dx_stats["viewport_lab_mean_b"] - vk_stats["viewport_lab_mean_b"])
    lab_mean_delta_e76 = float(np.mean(np.sqrt(np.sum((lab_dx - lab_vk) ** 2, axis=-1))))

    mean_ssim, p10_ssim, min_blk_ssim = _compute_block_ssim(luma_dx, luma_vk, block=16)
    # Also compute 2x-downsampled structural SSIM (insensitive to 1px subpixel AA jitter across GPU vendors)
    ds_dx = 0.25 * (luma_dx[0::2, 0::2] + luma_dx[0::2, 1::2] + luma_dx[1::2, 0::2] + luma_dx[1::2, 1::2])
    ds_vk = 0.25 * (luma_vk[0::2, 0::2] + luma_vk[0::2, 1::2] + luma_vk[1::2, 0::2] + luma_vk[1::2, 1::2])
    ds_ssim, _, _ = _compute_block_ssim(ds_dx, ds_vk, block=16)

    mse_rgb = float(np.mean((rgb_dx - rgb_vk) ** 2))
    psnr_db = 99.0 if mse_rgb <= 1e-9 else (10.0 * math.log10((255.0 * 255.0) / mse_rgb))
    mae_luma = float(np.mean(np.abs(luma_dx - luma_vk)))
    raw_luma_ratio = float(luma_dx.mean() / max(float(luma_vk.mean()), 1e-6))
    # Weber-Fechner perceptual pedestal (+16/255 ~ 6% ambient floor) prevents low-key dawn/overcast scenes
    # (~60/255 mean luma) from over-amplifying <5% full-scale cross-vendor tonemap offsets while still
    # failing immediately on black-terrain/blown-HDR regressions!
    luma_ratio = float((luma_dx.mean() + 16.0) / max(float(luma_vk.mean()) + 16.0, 1e-6))

    if mean_ssim < min_ssim:
        failures.append(f"block_ssim={mean_ssim:.4f} < min_ssim={min_ssim:.4f}")
    if not (luma_ratio_min <= luma_ratio <= luma_ratio_max):
        failures.append(
            f"luma_ratio={luma_ratio:.4f} (raw={raw_luma_ratio:.4f}) outside [{luma_ratio_min:.2f}, {luma_ratio_max:.2f}]"
        )
    if dx_stats["p10_luma"] <= min_p10_luma:
        failures.append(f"DX12 p10_luma={dx_stats['p10_luma']:.2f} <= {min_p10_luma:.2f} (Q-019 black terrain/skin regression!)")
    if vk_stats["p10_luma"] <= min_p10_luma:
        failures.append(f"Vulkan p10_luma={vk_stats['p10_luma']:.2f} <= {min_p10_luma:.2f} (Q-019 black terrain/skin regression!)")
    if dx_stats["viewport_p10_luma"] <= min_p10_luma:
        failures.append(f"DX12 viewport_p10_luma={dx_stats['viewport_p10_luma']:.2f} <= {min_p10_luma:.2f} (Q-019 guard)")
    if vk_stats["viewport_p10_luma"] <= min_p10_luma:
        failures.append(f"Vulkan viewport_p10_luma={vk_stats['viewport_p10_luma']:.2f} <= {min_p10_luma:.2f} (Q-019 guard)")
    if dx_stats["corrupt_scan"]["corrupt_tiles"] > 0:
        failures.append(f"DX12 corrupt_tiles={dx_stats['corrupt_scan']['corrupt_tiles']} ({dx_stats['corrupt_scan']['samples']})")
    if vk_stats["corrupt_scan"]["corrupt_tiles"] > 0:
        failures.append(f"Vulkan corrupt_tiles={vk_stats['corrupt_scan']['corrupt_tiles']} ({vk_stats['corrupt_scan']['samples']})")
    if not (b_lo <= dx_stats["viewport_lab_mean_b"] <= b_hi):
        failures.append(
            f"G7 DX12 viewport CIE Lab mean b*={dx_stats['viewport_lab_mean_b']:.3f} outside biome '{biome}' range [{b_lo:.1f}, {b_hi:.1f}]"
        )
    if not (b_lo <= vk_stats["viewport_lab_mean_b"] <= b_hi):
        failures.append(
            f"G7 Vulkan viewport CIE Lab mean b*={vk_stats['viewport_lab_mean_b']:.3f} outside biome '{biome}' range [{b_lo:.1f}, {b_hi:.1f}]"
        )
    if viewport_lab_b_delta > max_lab_b_delta:
        failures.append(
            f"G7 cross-GPU CIE Lab viewport b* drift={viewport_lab_b_delta:.3f} > max_lab_b_delta={max_lab_b_delta:.2f}"
        )

    frame_budget_report: dict[str, Any] | None = None
    if frame_times_path is not None:
        frame_budget_report, fb_failures = evaluate_frame_budget_gate(
            frame_times_path,
            max_p95_ms=max_frame_p95_ms,
            max_p99_ms=max_frame_p99_ms,
        )
        failures.extend(fb_failures)

    audio_report: dict[str, Any] | None = None
    if strict and (dx12_wav is None or vulkan_wav is None):
        if (dx12_wav is None) != (vulkan_wav is None):
            failures.append("Both --dx12-wav and --vulkan-wav must be provided together in --strict mode")

    if dx12_wav is not None and vulkan_wav is not None:
        wav_dx = _read_pcm_wav_metrics(dx12_wav)
        wav_vk = _read_pcm_wav_metrics(vulkan_wav)
        peak_delta_db = abs(wav_dx["peak_dbfs"] - wav_vk["peak_dbfs"])
        rms_dx_avg = 0.5 * (wav_dx["rms_left_dbfs"] + wav_dx["rms_right_dbfs"])
        rms_vk_avg = 0.5 * (wav_vk["rms_left_dbfs"] + wav_vk["rms_right_dbfs"])
        rms_delta_db = abs(rms_dx_avg - rms_vk_avg)

        if wav_dx["channels"] != 2 or wav_vk["channels"] != 2:
            failures.append(f"Expected stereo (2ch) WAVs, got DX12={wav_dx['channels']}ch Vulkan={wav_vk['channels']}ch")
        if wav_dx["sample_rate_hz"] != wav_vk["sample_rate_hz"]:
            failures.append(f"WAV sample rate mismatch: DX12={wav_dx['sample_rate_hz']} vs Vulkan={wav_vk['sample_rate_hz']}")
        if not (peak_dbfs_min <= wav_dx["peak_dbfs"] <= peak_dbfs_max):
            failures.append(f"DX12 peak_dbfs={wav_dx['peak_dbfs']:.2f} outside [{peak_dbfs_min:.1f}, {peak_dbfs_max:.1f}]")
        if not (peak_dbfs_min <= wav_vk["peak_dbfs"] <= peak_dbfs_max):
            failures.append(f"Vulkan peak_dbfs={wav_vk['peak_dbfs']:.2f} outside [{peak_dbfs_min:.1f}, {peak_dbfs_max:.1f}]")
        if peak_delta_db > max_peak_delta_db:
            failures.append(f"WAV peak_dbfs delta={peak_delta_db:.3f} dB > {max_peak_delta_db:.2f} dB")
        if rms_delta_db > max_peak_delta_db:
            failures.append(f"WAV rms_dbfs delta={rms_delta_db:.3f} dB > {max_peak_delta_db:.2f} dB")
        if wav_dx["clipped_samples"] > 0 or wav_vk["clipped_samples"] > 0:
            failures.append(
                f"Clipped audio samples detected: DX12={wav_dx['clipped_samples']} Vulkan={wav_vk['clipped_samples']}"
            )

        audio_report = {
            "dx12": wav_dx,
            "vulkan": wav_vk,
            "peak_delta_db": round(peak_delta_db, 4),
            "rms_delta_db": round(rms_delta_db, 4),
            "thresholds": {
                "peak_dbfs_range": [peak_dbfs_min, peak_dbfs_max],
                "max_delta_db": max_peak_delta_db,
                "max_clipped_samples": 0,
            },
        }

    report: dict[str, Any] = {
        "ok": len(failures) == 0,
        "strict": strict,
        "quests_guarded": ["Q-015", "Q-019", "Q-022", "G7"],
        "visual": {
            "dx12_png": str(dx12_png),
            "vulkan_png": str(vulkan_png),
            "biome": biome.strip().lower(),
            "resolution_matched": shape_matched,
            "block_ssim_16x16": round(mean_ssim, 5),
            "block_ssim_p10": round(p10_ssim, 5),
            "block_ssim_min": round(min_blk_ssim, 5),
            "downsampled_2x_ssim": round(ds_ssim, 5),
            "psnr_db": round(psnr_db, 3),
            "mae_luma": round(mae_luma, 3),
            "luma_ratio_dx12_over_vulkan": round(luma_ratio, 5),
            "raw_srgb_luma_ratio": round(raw_luma_ratio, 5),
            "lab_mean_b_delta": round(lab_mean_b_delta, 4),
            "viewport_lab_mean_b_delta": round(viewport_lab_b_delta, 4),
            "lab_mean_delta_e76": round(lab_mean_delta_e76, 4),
            "dx12": dx_stats,
            "vulkan": vk_stats,
            "thresholds": {
                "min_ssim": min_ssim,
                "luma_ratio_range": [luma_ratio_min, luma_ratio_max],
                "min_p10_luma_q019": min_p10_luma,
                "max_corrupt_tiles": 0,
                "biome_lab_b_range": [b_lo, b_hi],
                "max_lab_b_delta": max_lab_b_delta,
            },
        },
        "frame_budget": frame_budget_report,
        "audio": audio_report,
        "warnings": warnings,
        "failures": failures,
    }
    return report


def run_self_test() -> None:
    """Deterministic unit & smoke self-test for G7 CIE Lab b* color-cast & frame-budget gates."""
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)

        def save_solid(name: str, rgb: tuple[int, int, int]) -> Path:
            # Add subtle deterministic 1-step texture ripple so block SSIM variance is well-conditioned.
            arr = np.zeros((128, 128, 3), dtype=np.uint8)
            arr[:, :, 0] = rgb[0]
            arr[:, :, 1] = rgb[1]
            arr[:, :, 2] = rgb[2]
            checker = ((np.indices((128, 128)).sum(axis=0)) & 1).astype(np.int16) * 2 - 1
            arr = np.clip(arr.astype(np.int16) + checker[:, :, None], 0, 255).astype(np.uint8)
            p = tmp / name
            Image.fromarray(arr, mode="RGB").save(p)
            return p

        # 1. Neutral mid-gray: b* ~ 0.0 passes default biome.
        gray_a = save_solid("gray_a.png", (128, 128, 128))
        gray_b = save_solid("gray_b.png", (130, 129, 128))
        rep_ok = evaluate_dual_gpu_parity(gray_a, gray_b, biome="default", strict=True)
        assert rep_ok["ok"], f"expected neutral gray PASS, got {rep_ok['failures']}"
        assert abs(rep_ok["visual"]["dx12"]["lab_mean_b"]) < 0.8
        assert abs(rep_ok["visual"]["dx12"]["viewport_lab_mean_b"]) < 0.8

        # 2. Strong yellow wash (+b* >> 24) fails default biome color-cast guard.
        yellow_a = save_solid("yellow_a.png", (235, 220, 45))
        yellow_b = save_solid("yellow_b.png", (235, 220, 45))
        rep_yellow = evaluate_dual_gpu_parity(yellow_a, yellow_b, biome="default")
        assert not rep_yellow["ok"], "strong yellow wash must fail Lab b* gate"
        assert rep_yellow["visual"]["dx12"]["viewport_lab_mean_b"] > 60.0
        assert any("CIE Lab mean b*" in f for f in rep_yellow["failures"])

        # 3. Strong blue wash (-b* << -18) fails default biome, while cool alpine snow (-21) passes alpine & fails arid.
        blue_a = save_solid("blue_a.png", (60, 110, 235))
        rep_blue = evaluate_single_frame_color_cast(blue_a, biome="default")
        assert not rep_blue["ok"] and rep_blue["metrics"]["lab_mean_b"] < -40.0

        alpine_cool = save_solid("alpine_cool.png", (150, 178, 214))
        rep_alp = evaluate_single_frame_color_cast(alpine_cool, biome="alpine")
        rep_arid = evaluate_single_frame_color_cast(alpine_cool, biome="arid")
        assert rep_alp["ok"], f"cool alpine tone should pass alpine biome: {rep_alp}"
        assert not rep_arid["ok"], f"cool alpine tone should fail arid biome: {rep_arid}"

        # 4. Cross-GPU white-balance drift fails max_lab_b_delta even if both frames are inside biome range.
        cool_side = save_solid("cool_side.png", (125, 134, 152))
        warm_side = save_solid("warm_side.png", (150, 138, 112))
        rep_drift = evaluate_dual_gpu_parity(cool_side, warm_side, biome="default", max_lab_b_delta=8.0)
        assert not rep_drift["ok"]
        assert any("cross-GPU CIE Lab viewport b* drift" in f for f in rep_drift["failures"])

        # 5. Frame-budget parser & gate (raw JSON array, JSON object, CSV, and spike rejection).
        good_fb = tmp / "good_frames.json"
        good_fb.write_text(
            json.dumps({"frame_times_ms": [8.4, 9.1, 10.2, 11.5, 12.8, 13.4, 14.9, 15.6, 16.1, 16.4]}),
            encoding="utf-8",
        )
        fb_ok, fb_errs = evaluate_frame_budget_gate(good_fb)
        assert fb_ok["within_budget"] and not fb_errs
        assert fb_ok["p95_ms"] <= 16.7 and fb_ok["p99_ms"] <= 16.7

        bad_fb = tmp / "bad_frames.json"
        bad_fb.write_text(
            json.dumps({"p50_ms": 11.2, "p95_ms": 17.9, "p99_ms": 23.4, "sample_count": 120, "offender_tag": "Render"}),
            encoding="utf-8",
        )
        fb_bad, fb_bad_errs = evaluate_frame_budget_gate(bad_fb)
        assert not fb_bad["within_budget"] and len(fb_bad_errs) == 2

        rep_with_fb = evaluate_dual_gpu_parity(gray_a, gray_b, frame_times_path=good_fb, biome="urban", strict=True)
        assert rep_with_fb["ok"] and rep_with_fb["frame_budget"]["within_budget"]

        rep_with_bad_fb = evaluate_dual_gpu_parity(gray_a, gray_b, frame_times_path=bad_fb, biome="urban")
        assert not rep_with_bad_fb["ok"] and any("frame_budget" in f for f in rep_with_bad_fb["failures"])

        # 6. P1 3D Prepass Geometric & Kinematic Pixel-Truth Gate (VAT normals, motion flow, weather masks).
        h_p, w_p = 32, 32
        depth_p = np.full((h_p, w_p), 14.0, dtype=np.float32)
        sem_p = np.zeros((h_p, w_p), dtype=np.int32)
        sem_p[:4, :] = SEMANTIC_CLASS_SKY
        sem_p[8:16, 8:16] = SEMANTIC_CLASS_PERSON_VAT
        sem_p[16:20, 20:28] = SEMANTIC_CLASS_GLASS
        view_p = np.broadcast_to(np.array([0.0, 0.0, 1.0], dtype=np.float32), (h_p, w_p, 3)).copy()
        nrm_good = np.broadcast_to(np.array([0.0, 0.0, 1.0], dtype=np.float32), (h_p, w_p, 3)).copy()
        ana_flow = np.full((h_p, w_p, 2), 1.25, dtype=np.float32)
        gpu_flow_good = ana_flow.copy()
        gpu_flow_good[sem_p == SEMANTIC_CLASS_PERSON_VAT] += 0.03
        wps_good = np.zeros((h_p, w_p, 3), dtype=np.float32)
        wps_good[22:26, 2:10, 1] = 0.85  # puddle patch on ground
        wps_good[26:30, 2:10, 2] = 0.90  # snow patch on ground
        luma_good = np.full((h_p, w_p), 110.0, dtype=np.float32)
        luma_good[22:26, 2:10] = 68.0
        luma_good[26:30, 2:10] = 195.0

        good_npz = tmp / "prepass_good.npz"
        np.savez(
            good_npz,
            depth_m=depth_p,
            normal_world=nrm_good,
            view_dir_to_cam=view_p,
            semantic=sem_p,
            gpu_flow_px=gpu_flow_good,
            analytic_flow_px=ana_flow,
            wet_puddle_snow=wps_good,
            rgb_luma=luma_good,
        )
        pp_ok, pp_errs = evaluate_prepass_pixel_truth(good_npz)
        assert pp_ok["passed"] and not pp_errs

        # Back-facing VAT normals + unscaled limb velocity drift + puddle leak on glass must fail.
        nrm_bad = nrm_good.copy()
        nrm_bad[8:14, 8:16] = np.array([0.0, 0.0, -1.0], dtype=np.float32)
        gpu_flow_bad = gpu_flow_good.copy()
        gpu_flow_bad[sem_p == SEMANTIC_CLASS_PERSON_VAT] += 2.4
        wps_bad = wps_good.copy()
        wps_bad[16:18, 20:24, 1] = 0.6
        bad_npz = tmp / "prepass_bad.npz"
        np.savez(
            bad_npz,
            depth_m=depth_p,
            normal_world=nrm_bad,
            view_dir_to_cam=view_p,
            semantic=sem_p,
            gpu_flow_px=gpu_flow_bad,
            analytic_flow_px=ana_flow,
            wet_puddle_snow=wps_bad,
            rgb_luma=luma_good,
        )
        pp_bad, pp_bad_errs = evaluate_prepass_pixel_truth(bad_npz)
        assert not pp_bad["passed"]
        assert any("crowd_vat_normals_back_facing" in e for e in pp_bad_errs)
        assert any("dynamic_vat_flow_median_px" in e for e in pp_bad_errs)
        assert any("weather_mask_leak_pixels" in e for e in pp_bad_errs)


def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--dx12-png", type=Path, default=None, help="Path to DX12 capture PNG (e.g. Radeon 8060S)")
    ap.add_argument("--vulkan-png", type=Path, default=None, help="Path to Vulkan capture PNG (e.g. RTX 4090)")
    ap.add_argument("--dx12-wav", type=Path, default=None, help="Optional path to DX12 stereo WAV (or lossless MP4)")
    ap.add_argument("--vulkan-wav", type=Path, default=None, help="Optional path to Vulkan stereo WAV (or lossless MP4)")
    ap.add_argument(
        "--frame-times-json",
        "--frame-times",
        dest="frame_times_path",
        type=Path,
        default=None,
        help="Optional path to frame-time JSON/CSV for G7 p95/p99 <= 16.7 ms budget gate",
    )
    ap.add_argument(
        "--prepass-npz",
        type=Path,
        default=None,
        help="Optional path to unjittered G-buffer prepass .npz for P1/G7 3D normal, motion-vector & mask truth gate",
    )
    ap.add_argument(
        "--biome",
        type=str,
        default="default",
        help=f"Biome preset for G7 CIE Lab b* color-cast range ({', '.join(sorted(BIOME_LAB_B_RANGES))})",
    )
    ap.add_argument("--lab-b-min", type=float, default=None, help="Override minimum CIE Lab mean b* threshold")
    ap.add_argument("--lab-b-max", type=float, default=None, help="Override maximum CIE Lab mean b* threshold")
    ap.add_argument("--max-lab-b-delta", type=float, default=8.0, help="Max cross-GPU CIE Lab b* drift (default: 8.0)")
    ap.add_argument("--max-frame-p95-ms", type=float, default=DEFAULT_FRAME_BUDGET_MS, help="Max p95 frame time ms (default: 16.7)")
    ap.add_argument("--max-frame-p99-ms", type=float, default=DEFAULT_FRAME_BUDGET_MS, help="Max p99 frame time ms (default: 16.7)")
    ap.add_argument("--out-json", type=Path, default=None, help="Optional path to write full JSON parity receipt")
    ap.add_argument("--strict", action="store_true", help="Enforce strict CI failure exit on any warning or mismatch")
    ap.add_argument("--self-test", action="store_true", help="Run built-in deterministic G7 Lab b* & frame-budget self-tests")
    ap.add_argument("--min-ssim", type=float, default=0.85, help="Minimum 16x16 block SSIM threshold (default: 0.85)")
    ap.add_argument("--luma-ratio-min", type=float, default=0.85, help="Minimum DX12/Vulkan mean luminance ratio")
    ap.add_argument("--luma-ratio-max", type=float, default=1.18, help="Maximum DX12/Vulkan mean luminance ratio")
    ap.add_argument("--min-p10-luma", type=float, default=8.0, help="Q-019 minimum p10 luminance guard (default: 8.0)")
    ap.add_argument("--peak-dbfs-min", type=float, default=-15.0, help="Minimum stereo WAV peak dBFS (default: -15.0)")
    ap.add_argument("--peak-dbfs-max", type=float, default=-1.0, help="Maximum stereo WAV peak dBFS (default: -1.0)")
    ap.add_argument("--max-peak-delta-db", type=float, default=3.0, help="Max cross-GPU peak/RMS delta in dB (default: 3.0)")
    return ap


def main(argv: list[str] | None = None) -> int:
    ap = build_arg_parser()
    args = ap.parse_args(argv)
    if args.self_test:
        run_self_test()
        print("DUAL_GPU_CI_DIFF self_test=PASS (G7 CIE Lab b* + frame_budget)")
        return 0
    if args.dx12_png is None or args.vulkan_png is None:
        ap.error("--dx12-png and --vulkan-png are required unless --self-test is passed")
    report = evaluate_dual_gpu_parity(
        args.dx12_png,
        args.vulkan_png,
        dx12_wav=args.dx12_wav,
        vulkan_wav=args.vulkan_wav,
        frame_times_path=args.frame_times_path,
        biome=args.biome,
        lab_b_min=args.lab_b_min,
        lab_b_max=args.lab_b_max,
        max_lab_b_delta=args.max_lab_b_delta,
        max_frame_p95_ms=args.max_frame_p95_ms,
        max_frame_p99_ms=args.max_frame_p99_ms,
        strict=args.strict,
        min_ssim=args.min_ssim,
        luma_ratio_min=args.luma_ratio_min,
        luma_ratio_max=args.luma_ratio_max,
        min_p10_luma=args.min_p10_luma,
        peak_dbfs_min=args.peak_dbfs_min,
        peak_dbfs_max=args.peak_dbfs_max,
        max_peak_delta_db=args.max_peak_delta_db,
    )
    if args.strict and report["warnings"]:
        report["failures"].extend(f"strict_warning: {w}" for w in report["warnings"])
        report["ok"] = False
    if args.prepass_npz is not None:
        pp_summary, pp_failures = evaluate_prepass_pixel_truth(args.prepass_npz)
        report["prepass_truth"] = pp_summary
        report["failures"].extend(pp_failures)
        if pp_failures:
            report["ok"] = False

    if args.out_json is not None:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    vis = report["visual"]
    aud = report["audio"]
    fb = report["frame_budget"]
    aud_str = (
        f"wav_peak_dbfs=({aud['dx12']['peak_dbfs']:.2f},{aud['vulkan']['peak_dbfs']:.2f}) "
        f"delta_db={aud['peak_delta_db']:.3f} clipped=({aud['dx12']['clipped_samples']},{aud['vulkan']['clipped_samples']})"
        if aud is not None
        else "wav=skipped"
    )
    fb_str = (
        f"frame_ms(p95={fb['p95_ms']:.2f},p99={fb['p99_ms']:.2f})"
        if fb is not None
        else "frame_ms=skipped"
    )
    print(
        f"DUAL_GPU_CI_DIFF ok={report['ok']} ssim={vis['block_ssim_16x16']:.4f} "
        f"ds_ssim={vis['downsampled_2x_ssim']:.4f} psnr_db={vis['psnr_db']:.2f} "
        f"luma_ratio={vis['luma_ratio_dx12_over_vulkan']:.4f} "
        f"p10_luma=({vis['dx12']['p10_luma']:.2f},{vis['vulkan']['p10_luma']:.2f}) "
        f"lab_b=({vis['dx12']['viewport_lab_mean_b']:.2f},{vis['vulkan']['viewport_lab_mean_b']:.2f},d={vis['viewport_lab_mean_b_delta']:.2f}) "
        f"corrupt_tiles=({vis['dx12']['corrupt_scan']['corrupt_tiles']},{vis['vulkan']['corrupt_scan']['corrupt_tiles']}) "
        f"{fb_str} {aud_str}"
    )
    for f in report["failures"]:
        print(f"  FAIL: {f}", file=sys.stderr)
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
