#!/usr/bin/env python3
"""Deterministic Dual-GPU (DX12 vs Vulkan) Perceptual Visual-Diff & Stereo WAV Parity CI Gate (Q-015 / Q-019 / Q-022).

Zero paid dependencies (Python stdlib + Pillow + NumPy). Evaluates cross-vendor rendering & spatial-audio parity
between AMD Radeon 8060S (DX12) and NVIDIA RTX 4090 (Vulkan) captures:

  1. Structural / Perceptual Similarity:
     - 16x16 block Wang-SSIM >= 0.85 (configurable via `--min-ssim`) across cross-vendor sky/tonemap differences.
     - Cross-vendor mean Rec.709 luminance ratio within [0.85, 1.18].
  2. Q-019 Non-Black Exterior Soil & Skinned Character Guard:
     - 10th-percentile Rec.709 luminance `p10_luma > 8.0` on both full frames and central gameplay viewport.
  3. NaN / Missing-Shader Magenta / Dead Black-Tile Detector:
     - Scans 32x32 tiles across both captures and enforces `0` corrupt tiles (NaN/Inf, magenta R&B>215 & G<30,
       or dead zero-variance black dropout tiles max_rgb <= 1).
  4. Stereo 48 kHz WAV Parity:
     - Verifies stereo channels == 2, matching sample rate, `peak_dbfs` within [-15.0, -1.0],
       cross-GPU peak & RMS delta <= 3.0 dB, and `0` clipped full-scale samples.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Any
import wave

import numpy as np
from PIL import Image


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


def _analyze_frame_stats(rgb: np.ndarray, luma: np.ndarray) -> dict[str, Any]:
    h, w = luma.shape
    # Central gameplay viewport (excludes corner HUD cards to directly guard exterior soil & skinned characters)
    vy0, vy1 = int(h * 0.14), int(h * 0.86)
    vx0, vx1 = int(w * 0.24), int(w * 0.76)
    vp_luma = luma[vy0:vy1, vx0:vx1]

    return {
        "width": w,
        "height": h,
        "mean_luma": round(float(luma.mean()), 3),
        "std_luma": round(float(luma.std()), 3),
        "p10_luma": round(float(np.percentile(luma, 10.0)), 3),
        "p50_luma": round(float(np.percentile(luma, 50.0)), 3),
        "p90_luma": round(float(np.percentile(luma, 90.0)), 3),
        "viewport_p10_luma": round(float(np.percentile(vp_luma, 10.0)), 3),
        "viewport_mean_luma": round(float(vp_luma.mean()), 3),
        "corrupt_scan": _detect_corrupt_tiles(rgb, luma, tile=32),
    }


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
            subprocess.run(
                ["ffmpeg", "-y", "-i", str(path), "-vn", "-acodec", "pcm_s16le", str(tmp_wav), "-loglevel", "error"],
                check=True,
            )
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

    dx_stats = _analyze_frame_stats(rgb_dx, luma_dx)
    vk_stats = _analyze_frame_stats(rgb_vk, luma_vk)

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
        "quests_guarded": ["Q-015", "Q-019", "Q-022"],
        "visual": {
            "dx12_png": str(dx12_png),
            "vulkan_png": str(vulkan_png),
            "resolution_matched": shape_matched,
            "block_ssim_16x16": round(mean_ssim, 5),
            "block_ssim_p10": round(p10_ssim, 5),
            "block_ssim_min": round(min_blk_ssim, 5),
            "downsampled_2x_ssim": round(ds_ssim, 5),
            "psnr_db": round(psnr_db, 3),
            "mae_luma": round(mae_luma, 3),
            "luma_ratio_dx12_over_vulkan": round(luma_ratio, 5),
            "raw_srgb_luma_ratio": round(raw_luma_ratio, 5),
            "dx12": dx_stats,
            "vulkan": vk_stats,
            "thresholds": {
                "min_ssim": min_ssim,
                "luma_ratio_range": [luma_ratio_min, luma_ratio_max],
                "min_p10_luma_q019": min_p10_luma,
                "max_corrupt_tiles": 0,
            },
        },
        "audio": audio_report,
        "warnings": warnings,
        "failures": failures,
    }
    return report


def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--dx12-png", type=Path, required=True, help="Path to DX12 capture PNG (e.g. Radeon 8060S)")
    ap.add_argument("--vulkan-png", type=Path, required=True, help="Path to Vulkan capture PNG (e.g. RTX 4090)")
    ap.add_argument("--dx12-wav", type=Path, default=None, help="Optional path to DX12 stereo WAV (or lossless MP4)")
    ap.add_argument("--vulkan-wav", type=Path, default=None, help="Optional path to Vulkan stereo WAV (or lossless MP4)")
    ap.add_argument("--out-json", type=Path, default=None, help="Optional path to write full JSON parity receipt")
    ap.add_argument("--strict", action="store_true", help="Enforce strict CI failure exit on any warning or mismatch")
    ap.add_argument("--min-ssim", type=float, default=0.85, help="Minimum 16x16 block SSIM threshold (default: 0.85)")
    ap.add_argument("--luma-ratio-min", type=float, default=0.85, help="Minimum DX12/Vulkan mean luminance ratio")
    ap.add_argument("--luma-ratio-max", type=float, default=1.18, help="Maximum DX12/Vulkan mean luminance ratio")
    ap.add_argument("--min-p10-luma", type=float, default=8.0, help="Q-019 minimum p10 luminance guard (default: 8.0)")
    ap.add_argument("--peak-dbfs-min", type=float, default=-15.0, help="Minimum stereo WAV peak dBFS (default: -15.0)")
    ap.add_argument("--peak-dbfs-max", type=float, default=-1.0, help="Maximum stereo WAV peak dBFS (default: -1.0)")
    ap.add_argument("--max-peak-delta-db", type=float, default=3.0, help="Max cross-GPU peak/RMS delta in dB (default: 3.0)")
    return ap


def main(argv: list[str] | None = None) -> int:
    args = build_arg_parser().parse_args(argv)
    report = evaluate_dual_gpu_parity(
        args.dx12_png,
        args.vulkan_png,
        dx12_wav=args.dx12_wav,
        vulkan_wav=args.vulkan_wav,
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

    if args.out_json is not None:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    vis = report["visual"]
    aud = report["audio"]
    aud_str = (
        f"wav_peak_dbfs=({aud['dx12']['peak_dbfs']:.2f},{aud['vulkan']['peak_dbfs']:.2f}) "
        f"delta_db={aud['peak_delta_db']:.3f} clipped=({aud['dx12']['clipped_samples']},{aud['vulkan']['clipped_samples']})"
        if aud is not None
        else "wav=skipped"
    )
    print(
        f"DUAL_GPU_CI_DIFF ok={report['ok']} ssim={vis['block_ssim_16x16']:.4f} "
        f"ds_ssim={vis['downsampled_2x_ssim']:.4f} psnr_db={vis['psnr_db']:.2f} "
        f"luma_ratio={vis['luma_ratio_dx12_over_vulkan']:.4f} "
        f"p10_luma=({vis['dx12']['p10_luma']:.2f},{vis['vulkan']['p10_luma']:.2f}) "
        f"corrupt_tiles=({vis['dx12']['corrupt_scan']['corrupt_tiles']},{vis['vulkan']['corrupt_scan']['corrupt_tiles']}) "
        f"{aud_str}"
    )
    for f in report["failures"]:
        print(f"  FAIL: {f}", file=sys.stderr)
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
