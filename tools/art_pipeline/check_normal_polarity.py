"""Automated OpenGL (+G = up) normal-map polarity, BC7/BC5 & mipmap checker."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

import numpy as np
from PIL import Image

from ktx2_io import (
    VK_FORMAT_BC5_UNORM_BLOCK,
    VK_FORMAT_BC7_SRGB_BLOCK,
    VK_FORMAT_BC7_UNORM_BLOCK,
    decode_ktx2_mip0_map,
    read_ktx2,
)

LUMA = np.array([0.2126, 0.7152, 0.0722], dtype=np.float64)
INTENTIONALLY_METALLIC_STEMS = (
    "bare-steel",
    "brushed-aluminum",
    "copper",
    "brass",
    "mirror-glass",
    "vehicle-coat",
    "v53-anodized-hvac-louver",
    "v53-hammered-copper",
    "rural-fluted-steel",
    "rural-patinated-zinc",
)
SINGLE_MIP_VAT_FILES = frozenset({"vat_pos.ktx2", "vat_nrm.ktx2"})


def _water_expected_green(size: int = 256) -> np.ndarray:
    y, x = np.mgrid[0:size, 0:size] * (2 * np.pi / size)
    slope_x = np.zeros_like(x)
    slope_y = np.zeros_like(x)
    for fx, fy, amplitude, phase in (
        (6, 2, 0.023, 1.2),
        (4, -3, 0.014, 2.1),
        (11, 4, 0.006, 0.3),
    ):
        v = amplitude * np.cos(
            fx * x + fy * y + phase + 0.95 * np.sin(y) + 0.5 * np.sin(2 * x - y)
        )
        slope_x += (fx + np.cos(2 * x - y)) * v
        slope_y += (fy + 0.95 * np.cos(y) - 0.5 * np.cos(2 * x - y)) * v
    normal = np.stack((-slope_x, slope_y, np.ones_like(x)), axis=2)
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    return normal[..., 1]


def _corrcoef(a: np.ndarray, b: np.ndarray) -> float | None:
    a_flat = a.ravel().astype(np.float64)
    b_flat = b.ravel().astype(np.float64)
    if a_flat.std() < 1e-8 or b_flat.std() < 1e-8:
        return None
    val = float(np.corrcoef(a_flat, b_flat)[0, 1])
    return val if np.isfinite(val) else None


def _check_normal_array(name: str, rgb: np.ndarray) -> list[str]:
    errors: list[str] = []
    vec = rgb[..., :3].astype(np.float64) / 127.5 - 1.0
    pos_z_fraction = float(np.mean(vec[..., 2] > 0.0))
    if pos_z_fraction < 0.99 or float(vec[..., 2].mean()) <= 0.5:
        errors.append(
            f"{name}: invalid tangent-space normal Z distribution (pos_z={pos_z_fraction:.4f}, mean_z={vec[..., 2].mean():.3f})"
        )
    norms = np.linalg.norm(vec, axis=2)
    if float(norms.min()) <= 0.05 or float(np.median(norms)) < 0.5:
        errors.append(
            f"{name}: degenerate normal vectors (min_norm={norms.min():.4f}, median_norm={np.median(norms):.4f})"
        )
    return errors


def check_normal_polarity(assets_dir: Path) -> dict:
    surfaces_dir = assets_dir / "kits/surfaces"
    vegetation_dir = assets_dir / "kits/vegetation"
    decals_dir = assets_dir / "kits/decals"
    shared_dir = assets_dir / "kits/shared_pbr"
    char_tex_dir = assets_dir / "kits/characters/textures"

    surface_normals = sorted(surfaces_dir.glob("*-nor_gl.ktx2")) if surfaces_dir.is_dir() else []
    surface_pngs = sorted(surfaces_dir.glob("*-nor_gl.png")) if surfaces_dir.is_dir() else []
    veg_normals = (
        sorted(vegetation_dir.glob("*-normal.ktx2")) + sorted(vegetation_dir.glob("*-nor_gl.ktx2"))
        if vegetation_dir.is_dir()
        else []
    )
    decal_normals = sorted(decals_dir.glob("*-nor_gl.ktx2")) if decals_dir.is_dir() else []
    shared_normals = sorted(shared_dir.glob("*-nor_gl.ktx2")) if shared_dir.is_dir() else []
    char_normals = sorted(char_tex_dir.glob("*-nor_gl.ktx2")) if char_tex_dir.is_dir() else []

    to_decode: set[Path] = set()
    for path in surface_normals:
        to_decode.add(path)
        stem = path.name[: -len("-nor_gl.ktx2")]
        for suffix in ("arm", "Diffuse"):
            cand = surfaces_dir / f"{stem}-{suffix}.ktx2"
            if cand.exists():
                to_decode.add(cand)
    for path in veg_normals:
        to_decode.add(path)
        if path.name.endswith("-normal.ktx2"):
            species = path.name[: -len("-normal.ktx2")]
            for cand in (
                vegetation_dir / f"{species}-bark.ktx2",
                vegetation_dir / f"{species}-arm.ktx2",
            ):
                if cand.exists():
                    to_decode.add(cand)
        else:
            stem = path.name[: -len("-nor_gl.ktx2")]
            for suffix in ("arm", "Diffuse"):
                cand = vegetation_dir / f"{stem}-{suffix}.ktx2"
                if cand.exists():
                    to_decode.add(cand)
    for path in decal_normals:
        to_decode.add(path)
        stem = path.name[: -len("-nor_gl.ktx2")]
        for suffix in ("arm", "Diffuse"):
            cand = decals_dir / f"{stem}-{suffix}.ktx2"
            if cand.exists():
                to_decode.add(cand)
    for path in shared_normals:
        to_decode.add(path)
        stem = path.name[: -len("-nor_gl.ktx2")]
        for suffix in ("arm", "Diffuse"):
            cand = shared_dir / f"{stem}-{suffix}.ktx2"
            if cand.exists():
                to_decode.add(cand)
    for path in char_normals:
        to_decode.add(path)
        stem = path.name[: -len("-nor_gl.ktx2")]
        for suffix in ("arm", "Diffuse"):
            cand = char_tex_dir / f"{stem}-{suffix}.ktx2"
            if cand.exists():
                to_decode.add(cand)

    decoded_mip0 = decode_ktx2_mip0_map(sorted(to_decode)) if to_decode else {}
    ktx2_headers = {p: read_ktx2(p) for p in to_decode}

    results: list[dict] = []
    errors: list[str] = []

    def inspect_triplet_ktx2(normal_path: Path, folder: Path, *, uv_atlas: bool = False) -> None:
        stem = normal_path.name[: -len("-nor_gl.ktx2")]
        img = ktx2_headers[normal_path]
        mip0 = decoded_mip0[normal_path]
        item_errors = _check_normal_array(normal_path.name, mip0)
        g = mip0[..., 1].astype(np.float64) - 127.5
        r = mip0[..., 0].astype(np.float64) - 127.5

        corr_ao = None
        corr_lum = None
        corr_water = None

        if stem == "water":
            expected_g = _water_expected_green(mip0.shape[0])
            corr_water = _corrcoef(g, expected_g)
            if corr_water is None or corr_water < 0.98:
                item_errors.append(
                    f"{normal_path.name}: water wave normal polarity mismatch (corr={corr_water})"
                )
        elif not uv_atlas:
            arm_path = folder / f"{stem}-arm.ktx2"
            dif_path = folder / f"{stem}-Diffuse.ktx2"
            if arm_path in decoded_mip0:
                ao = decoded_mip0[arm_path][..., 0].astype(np.float64)
                dao_dv = np.roll(ao, -1, axis=0) - np.roll(ao, 1, axis=0)
                corr_ao = _corrcoef(g, dao_dv)
                if corr_ao is not None and ao.std() >= 5.0 and g.std() >= 3.0 and corr_ao < -0.10:
                    item_errors.append(
                        f"{normal_path.name}: DirectX (-dH/dv) polarity detected (corr(G, dAO/dv)={corr_ao:+.3f})"
                    )
                if corr_ao is not None and g.std() < 3.0 and r.std() >= 10.0:
                    dao_du = np.roll(ao, -1, axis=1) - np.roll(ao, 1, axis=1)
                    corr_x = _corrcoef(r, -dao_du)
                    if corr_x is not None and corr_x < 0.10:
                        item_errors.append(
                            f"{normal_path.name}: unexpected rib X polarity (corr(R, -dAO/du)={corr_x:+.3f})"
                        )
            if dif_path in decoded_mip0:
                dif = decoded_mip0[dif_path][..., :3].astype(np.float64)
                lum = dif @ LUMA
                dl_dv = np.roll(lum, -1, axis=0) - np.roll(lum, 1, axis=0)
                corr_lum = _corrcoef(g, dl_dv)
                if (corr_ao is None or abs(corr_ao) < 0.10) and g.std() < 3.0 and corr_lum is not None and corr_lum < 0.10:
                    item_errors.append(
                        f"{normal_path.name}: DirectX (-dH/dv) polarity vs luma (corr={corr_lum:+.3f})"
                    )

        errors.extend(item_errors)
        results.append(
            {
                "file": normal_path.relative_to(assets_dir).as_posix(),
                "format": "ktx2",
                "vk_format": img.vk_format,
                "width": img.width,
                "height": img.height,
                "levels": img.level_count,
                "corr_ao": round(corr_ao, 4) if corr_ao is not None else None,
                "corr_luma": round(corr_lum, 4) if corr_lum is not None else None,
                "corr_water": round(corr_water, 4) if corr_water is not None else None,
                "passed": not item_errors,
            }
        )

    def inspect_surface_png(normal_path: Path) -> None:
        stem = normal_path.name[: -len("-nor_gl.png")]
        with Image.open(normal_path) as im:
            rgb = np.asarray(im.convert("RGB"), dtype=np.uint8)
        item_errors = _check_normal_array(normal_path.name, rgb)
        g = rgb[..., 1].astype(np.float64) - 127.5
        corr_lum = None
        dif_path = surfaces_dir / f"{stem}-Diffuse.png"
        if dif_path.exists():
            with Image.open(dif_path) as dm:
                dif = np.asarray(dm.convert("RGB"), dtype=np.float64)
            lum = dif @ LUMA
            dl_dv = np.roll(lum, -1, axis=0) - np.roll(lum, 1, axis=0)
            corr_lum = _corrcoef(g, dl_dv)
            if corr_lum is None or corr_lum < 0.10:
                item_errors.append(
                    f"{normal_path.name}: expected OpenGL (+G = up) polarity vs luma (corr={corr_lum})"
                )
        errors.extend(item_errors)
        results.append(
            {
                "file": normal_path.relative_to(assets_dir).as_posix(),
                "format": "png",
                "width": int(rgb.shape[1]),
                "height": int(rgb.shape[0]),
                "levels": 1,
                "corr_ao": None,
                "corr_luma": round(corr_lum, 4) if corr_lum is not None else None,
                "corr_water": None,
                "passed": not item_errors,
            }
        )

    def inspect_vegetation_ktx2(normal_path: Path) -> None:
        if normal_path.name.endswith("-nor_gl.ktx2"):
            inspect_triplet_ktx2(normal_path, vegetation_dir)
            return
        species = normal_path.name[: -len("-normal.ktx2")]
        img = ktx2_headers[normal_path]
        mip0 = decoded_mip0[normal_path]
        item_errors = _check_normal_array(normal_path.name, mip0)
        g = mip0[..., 1].astype(np.float64) - 127.5
        corr_lum = None
        bark_path = vegetation_dir / f"{species}-bark.ktx2"
        if bark_path in decoded_mip0:
            bark = decoded_mip0[bark_path][..., :3].astype(np.float64)
            lum = bark @ LUMA
            dl_dv = np.roll(lum, -1, axis=0) - np.roll(lum, 1, axis=0)
            corr_lum = _corrcoef(g, dl_dv)
            if corr_lum is None or corr_lum < 0.10:
                item_errors.append(
                    f"{normal_path.name}: expected OpenGL (+G = up) polarity vs bark luma (corr={corr_lum})"
                )
        errors.extend(item_errors)
        results.append(
            {
                "file": normal_path.relative_to(assets_dir).as_posix(),
                "format": "ktx2",
                "vk_format": img.vk_format,
                "width": img.width,
                "height": img.height,
                "levels": img.level_count,
                "corr_ao": None,
                "corr_luma": round(corr_lum, 4) if corr_lum is not None else None,
                "corr_water": None,
                "passed": not item_errors,
            }
        )

    for path in surface_normals:
        inspect_triplet_ktx2(path, surfaces_dir)
    for path in surface_pngs:
        inspect_surface_png(path)
    for path in veg_normals:
        inspect_vegetation_ktx2(path)
    for path in decal_normals:
        inspect_triplet_ktx2(path, decals_dir)
    for path in shared_normals:
        inspect_triplet_ktx2(path, shared_dir)
    for path in char_normals:
        stem = path.name[: -len("-nor_gl.ktx2")]
        inspect_triplet_ktx2(path, char_tex_dir, uv_atlas=(stem in ("char_skin", "char_eye")))

    if not results:
        errors.append(f"No normal maps found under {assets_dir / 'kits'}")

    return {
        "checked": len(results),
        "passed": not errors,
        "errors": errors,
        "maps": results,
    }


def check_mipmaps(assets_dir: Path, *, strict_p2: bool = False) -> dict:
    kits = assets_dir / "kits"
    ktx2_files = sorted(kits.rglob("*.ktx2")) if kits.is_dir() else []
    errors: list[str] = []
    ktx2_checked = 0
    rgba8_ktx2 = 0
    bc7_ktx2 = 0
    bc5_ktx2 = 0
    surface_veg_bytes = 0
    arm_paths_to_check: list[Path] = []

    for path in ktx2_files:
        try:
            img = read_ktx2(path)
        except (OSError, ValueError, Exception) as exc:
            errors.append(f"{path.relative_to(assets_dir).as_posix()}: {exc}")
            continue
        expected_levels = (
            1 if path.name in SINGLE_MIP_VAT_FILES else max(img.width, img.height).bit_length()
        )
        if img.level_count != expected_levels:
            errors.append(
                f"{path.relative_to(assets_dir).as_posix()}: has {img.level_count} mip levels, expected {expected_levels}"
            )
        if img.is_rgba8:
            rgba8_ktx2 += 1
        elif img.vk_format in (VK_FORMAT_BC7_UNORM_BLOCK, VK_FORMAT_BC7_SRGB_BLOCK):
            bc7_ktx2 += 1
        elif img.vk_format == VK_FORMAT_BC5_UNORM_BLOCK:
            bc5_ktx2 += 1
        rel = path.relative_to(kits).as_posix()
        if rel.startswith("surfaces/") or rel.startswith("vegetation/"):
            surface_veg_bytes += img.uncompressed_gpu_bytes()
            if path.name.endswith("-arm.ktx2"):
                stem = path.name[: -len("-arm.ktx2")]
                if stem not in INTENTIONALLY_METALLIC_STEMS:
                    arm_paths_to_check.append(path)
        elif rel.startswith("shared_pbr/") and path.name.endswith("-arm.ktx2"):
            stem = path.name[: -len("-arm.ktx2")]
            if not stem.startswith("emb_") and stem not in INTENTIONALLY_METALLIC_STEMS:
                arm_paths_to_check.append(path)
        elif rel.startswith("characters/textures/") and path.name.endswith("-arm.ktx2"):
            arm_paths_to_check.append(path)
        ktx2_checked += 1

    surface_pngs = []
    for sub in ("surfaces", "vegetation"):
        folder = kits / sub
        if folder.is_dir():
            surface_pngs.extend(sorted(p.relative_to(assets_dir).as_posix() for p in folder.glob("*.png")))

    dielectric_chroma_leaks = 0
    if strict_p2:
        if rgba8_ktx2 > 0:
            errors.append(f"{rgba8_ktx2} uncompressed RGBA8 KTX2 files remain (BC7/BC5 required)")
        if surface_pngs:
            errors.append(f"{len(surface_pngs)} un-mipmapped PNG surface/vegetation textures remain")
        if arm_paths_to_check:
            decoded_arms = decode_ktx2_mip0_map(arm_paths_to_check)
            for arm_path, arr in decoded_arms.items():
                max_b = int(arr[..., 2].max())
                if max_b > 5:
                    dielectric_chroma_leaks += 1
                    errors.append(
                        f"{arm_path.relative_to(assets_dir).as_posix()}: dielectric ARM metallic chroma leak B_max={max_b}/255 > 5"
                    )
        vram_mib = surface_veg_bytes / (1024.0 * 1024.0)
        if vram_mib > 360.0:
            errors.append(f"surface+vegetation KTX2 VRAM {vram_mib:.1f} MiB exceeds 360 MiB cap")

    return {
        "ktx2_checked": ktx2_checked,
        "rgba8_ktx2": rgba8_ktx2,
        "bc7_ktx2": bc7_ktx2,
        "bc5_ktx2": bc5_ktx2,
        "surface_veg_vram_mib": round(surface_veg_bytes / (1024.0 * 1024.0), 2),
        "dielectric_chroma_leaks": dielectric_chroma_leaks,
        "unmipmapped_surface_pngs": len(surface_pngs),
        "passed": not errors,
        "errors": errors,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assets", type=Path, default=Path(__file__).resolve().parents[2] / "assets")
    args = parser.parse_args()
    report = check_normal_polarity(args.assets.resolve())
    print(json.dumps(report, indent=2))
    return int(not report["passed"])


if __name__ == "__main__":
    sys.exit(main())
