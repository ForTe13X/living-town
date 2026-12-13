"""v33 Cinema Frontier 2K PBR & 35mm Poster KTX2 Baker (Report 48 -> Live Bevy 0.20.1).

Promotes all 5 verified seamless (`tile_seam_rmse = 0.00`) 2048x2048 5-channel Megascans-grade
PBR sets from `local/research/cinema_frontier_poc/pbr_2k/` into GPU-native Zstd-supercompressed
KTX2 textures under `assets/kits/surfaces/`:
  - `cinema-haussmann-limestone-{Diffuse,nor_gl,arm,depth}.ktx2`
  - `cinema-parisian-cobblestone-{Diffuse,nor_gl,arm,depth}.ktx2`
  - `cinema-parisian-flagstone-{Diffuse,nor_gl,arm,depth}.ktx2`
  - `cinema-nuclear-concrete-{Diffuse,nor_gl,arm,depth}.ktx2`
  - `cinema-industrial-steel-{Diffuse,nor_gl,arm,depth}.ktx2`

Plus bakes the 2 backlit French New Wave 35mm lithograph cinema poster vitrines into
`assets/kits/cinema_posters/` (`poster-quatre-cents-coups.ktx2`, `poster-cleo-5-a-7.ktx2`).
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

REPO_ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = REPO_ROOT / "tools"
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from art_pipeline import ktx2_io  # noqa: E402

MANIFEST_PATH = Path(r"E:\Dev\Bevy\survival-lab-audit\local\research\cinema_frontier_poc\pbr_2k_manifest.json")
SURFACES_DIR = REPO_ROOT / "assets" / "kits" / "surfaces"
POSTERS_DIR = REPO_ROOT / "assets" / "kits" / "cinema_posters"


def build_mip_chain(arr: np.ndarray, is_normal: bool = False) -> list[np.ndarray]:
    mips = [arr]
    cur = arr
    h, w = cur.shape[:2]
    while h > 1 or w > 1:
        nh, nw = max(1, h // 2), max(1, w // 2)
        im = Image.fromarray(cur, mode="RGBA").resize((nw, nh), Image.Resampling.LANCZOS)
        nxt = np.array(im, dtype=np.uint8)
        if is_normal:
            v = nxt[..., :3].astype(np.float32) / 127.5 - 1.0
            ln = np.sqrt(np.sum(v * v, axis=-1, keepdims=True) + 1e-6)
            v /= ln
            nxt[..., :3] = np.clip((v * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
        mips.append(nxt)
        cur = nxt
        h, w = nh, nw
    return mips


def load_rgba(path: Path, target_size: tuple[int, int] | None = None) -> np.ndarray:
    im = Image.open(path).convert("RGBA")
    if target_size is not None and im.size != target_size:
        im = im.resize(target_size, Image.Resampling.LANCZOS)
    return np.array(im, dtype=np.uint8)


def load_gray01(path: Path, target_size: tuple[int, int] | None = None) -> np.ndarray:
    im = Image.open(path)
    arr = np.array(im, dtype=np.float32)
    if arr.ndim == 3:
        arr = arr[..., 0]
    if arr.max() > 255.0:
        arr = arr / 65535.0
    else:
        arr = arr / 255.0
    if target_size is not None and (arr.shape[1], arr.shape[0]) != target_size:
        pil_f = Image.fromarray(np.clip(arr * 255.0, 0, 255).astype(np.uint8), mode="L")
        pil_f = pil_f.resize(target_size, Image.Resampling.LANCZOS)
        arr = np.array(pil_f, dtype=np.float32) / 255.0
    return np.clip(arr, 0.0, 1.0)


def main() -> None:
    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    SURFACES_DIR.mkdir(parents=True, exist_ok=True)
    POSTERS_DIR.mkdir(parents=True, exist_ok=True)

    jobs: list[dict] = []

    for mat in manifest["materials"]:
        slug = mat["slug"]
        out_prefix = f"cinema-{slug.replace('_', '-')}"
        print(f"Preparing 2048x2048 5-channel PBR pack: {out_prefix}...", flush=True)

        albedo = load_rgba(Path(mat["albedo"]), (2048, 2048))
        normal = load_rgba(Path(mat["normal"]), (2048, 2048))
        ao = load_gray01(Path(mat["ao"]), (2048, 2048))
        rough = load_gray01(Path(mat["roughness"]), (2048, 2048))

        # Calibrated metallic map: dielectric 0.02 for stone/concrete, 0.68 for riveted turbine steel
        if slug == "industrial_steel":
            metal = np.clip(0.35 + 0.42 * ao - 0.25 * rough, 0.22, 0.76)
        else:
            metal = np.full_like(ao, 0.02, dtype=np.float32)

        arm = np.zeros((2048, 2048, 4), dtype=np.uint8)
        arm[..., 0] = np.clip(ao * 255.0, 0, 255).astype(np.uint8)
        arm[..., 1] = np.clip(rough * 255.0, 0, 255).astype(np.uint8)
        arm[..., 2] = np.clip(metal * 255.0, 0, 255).astype(np.uint8)
        arm[..., 3] = 255

        # Inverted depth map (`0.0 = raised crown`, `1.0 = deepest mortar crevice`) at 1024x1024
        # for Bevy StandardMaterial::depth_map (ParallaxMappingMethod::Relief) + PatchyWetness puddles!
        height_1k = load_gray01(Path(mat["height_16bit"]), (1024, 1024))
        depth_u8 = np.clip((1.0 - height_1k) * 255.0, 0, 255).astype(np.uint8)
        height_u8 = np.clip(height_1k * 255.0, 0, 255).astype(np.uint8)
        depth_rgba = np.zeros((1024, 1024, 4), dtype=np.uint8)
        depth_rgba[..., 0] = depth_u8   # R: Bevy depth_map (0=top, 1=deep crevice)
        depth_rgba[..., 1] = height_u8  # G: original height (1=crown, 0=crevice)
        depth_rgba[..., 2] = depth_u8
        depth_rgba[..., 3] = 255

        jobs.extend(
            [
                {
                    "format": "bc7-srgb",
                    "levels": build_mip_chain(albedo, is_normal=False),
                    "output": SURFACES_DIR / f"{out_prefix}-Diffuse.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v33 Cinema Frontier 2K PBR Baker",
                },
                {
                    "format": "bc5-unorm",
                    "levels": build_mip_chain(normal, is_normal=True),
                    "output": SURFACES_DIR / f"{out_prefix}-nor_gl.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v33 Cinema Frontier 2K PBR Baker",
                },
                {
                    "format": "bc7-unorm",
                    "levels": build_mip_chain(arm, is_normal=False),
                    "output": SURFACES_DIR / f"{out_prefix}-arm.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v33 Cinema Frontier 2K PBR Baker",
                },
                {
                    "format": "bc7-unorm",
                    "levels": build_mip_chain(depth_rgba, is_normal=False),
                    "output": SURFACES_DIR / f"{out_prefix}-depth.ktx2",
                    "preserve_alpha": False,
                    "fast": True,
                    "writer": "Survival Lab v33 Cinema Frontier 2K PBR Baker",
                },
            ]
        )

    # Bake the 2 authentic 1959/1962 French New Wave 35mm cinema lithograph poster vitrines (768x1024 BC7 sRGB)
    poster_specs = [
        ("poster-quatre-cents-coups.ktx2", Path(manifest["graphics"]["poster_truffaut"])),
        ("poster-cleo-5-a-7.ktx2", Path(manifest["graphics"]["poster_varda"])),
    ]
    for out_name, src_path in poster_specs:
        if not src_path.exists():
            raise FileNotFoundError(f"Missing poster source: {src_path}")
        print(f"Preparing 768x1024 backlit 35mm cinema poster: {out_name}...", flush=True)
        rgba = load_rgba(src_path, (768, 1024))
        jobs.append(
            {
                "format": "bc7-srgb",
                "levels": build_mip_chain(rgba, is_normal=False),
                "output": POSTERS_DIR / out_name,
                "preserve_alpha": False,
                "fast": True,
                "writer": "Survival Lab v33 Cinema Frontier Poster Baker",
            }
        )

    ktx2_io.batch_encode_raw_mips(jobs, zstd_level=12)

    total_mb = 0.0
    max_mb = 0.0
    for j in jobs:
        p = Path(j["output"])
        info = ktx2_io.read_ktx2(p)
        mb = p.stat().st_size / (1024.0 * 1024.0)
        total_mb += mb
        max_mb = max(max_mb, mb)
        assert mb < 9.5, f"File exceeds GitHub hygiene cap: {p} ({mb:.2f} MiB)"
        print(f"  -> {p.name:48s} {info.width}x{info.height} ({mb:.2f} MiB)", flush=True)

    print(
        f"BAKE_V33_CINEMA_2K_OK count={len(jobs)} total_mib={total_mb:.2f} max_mib={max_mb:.2f}",
        flush=True,
    )


if __name__ == "__main__":
    main()
