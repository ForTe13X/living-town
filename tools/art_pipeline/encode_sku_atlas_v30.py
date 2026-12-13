"""v30 Tier-2 Million-SKU Virtual Atlas KTX2 Encoder (Report 42 Phase 2).

Encodes the 120-SKU high-resolution virtual label atlas (8 columns x 15 rows) into
power-of-two GPU-compressed BC7 + Zstd KTX2 textures under `assets/kits/surfaces/`:
  - `sku_label_atlas_120-Diffuse.ktx2` (2048x2048, bc7-srgb)
  - `sku_label_atlas_120-arm.ktx2`     (1024x1024, bc7-unorm: per-tier AO / Roughness / Metallic foil!)

Columns 0..1 = Commodity / Bulk Matte Paper (roughness 0.80, metallic 0.02)
Columns 2..4 = Craft / Artisanal Satin Stock (roughness 0.50, metallic 0.14)
Columns 5..7 = Luxury Metallic Gold-Foil Reserve (roughness 0.28, metallic 0.68)
"""
from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
from PIL import Image

REPO_ROOT = Path(__file__).resolve().parents[2]
TOOLS_DIR = REPO_ROOT / "tools"
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from art_pipeline import ktx2_io  # noqa: E402

SRC_ATLAS = Path(
    r"E:\Dev\Bevy\survival-lab-audit\local\research\million_sku_asset_poc\labels\shelf_120_sku_virtual_atlas.png"
)
SURFACES_DIR = REPO_ROOT / "assets" / "kits" / "surfaces"


def build_mip_chain(arr: np.ndarray) -> list[np.ndarray]:
    mips = [arr]
    cur = arr
    h, w = cur.shape[:2]
    while h > 1 or w > 1:
        nh, nw = max(1, h // 2), max(1, w // 2)
        im = Image.fromarray(cur, mode="RGBA").resize((nw, nh), Image.Resampling.LANCZOS)
        cur = np.array(im, dtype=np.uint8)
        mips.append(cur)
        h, w = nh, nw
    return mips


def build_tier_arm_map(size: int = 1024) -> np.ndarray:
    """Build 1024x1024 linear ARM map (R=AO, G=Roughness, B=Metallic) matching the 8x15 SKU grid."""
    arm = np.zeros((size, size, 4), dtype=np.uint8)
    arm[..., 0] = 242  # subtle crisp ambient occlusion
    arm[..., 3] = 255

    col_w = size // 8
    for col in range(8):
        x0 = col * col_w
        x1 = size if col == 7 else (col + 1) * col_w
        if col <= 1:
            rough, metal = 204, 6   # Bulk paper label: R=0.80, M=0.02
        elif col <= 4:
            rough, metal = 128, 36  # Craft satin label: R=0.50, M=0.14
        else:
            rough, metal = 72, 174  # Luxury foil label: R=0.28, M=0.68
        arm[:, x0:x1, 1] = rough
        arm[:, x0:x1, 2] = metal

    # Subtle gold foil border accent along each cell's top/bottom header band
    row_h = size / 15.0
    for row in range(15):
        y0 = int(round(row * row_h))
        y1 = min(size, y0 + max(3, int(round(row_h * 0.14))))
        # Header band is slightly glossier / metallic on craft & luxury tiers
        arm[y0:y1, 2 * col_w :, 1] = np.minimum(arm[y0:y1, 2 * col_w :, 1], 88)
        arm[y0:y1, 5 * col_w :, 2] = 212

    return arm


def main() -> None:
    if not SRC_ATLAS.exists():
        raise FileNotFoundError(f"Missing Report 42 source atlas: {SRC_ATLAS}")

    im = Image.open(SRC_ATLAS).convert("RGBA")
    # Resample cleanly to power-of-two 2048x2048 for universal Vulkan/DX12/Metal/ASTC mipmaps
    im_2k = im.resize((2048, 2048), Image.Resampling.LANCZOS)
    diffuse_arr = np.array(im_2k, dtype=np.uint8)
    arm_arr = build_tier_arm_map(1024)

    out_diff = SURFACES_DIR / "sku_label_atlas_120-Diffuse.ktx2"
    out_arm = SURFACES_DIR / "sku_label_atlas_120-arm.ktx2"

    jobs = [
        {
            "format": "bc7-srgb",
            "levels": build_mip_chain(diffuse_arr),
            "output": out_diff,
            "preserve_alpha": False,
            "fast": True,
            "writer": "Survival Lab v30 120-SKU Virtual Atlas",
        },
        {
            "format": "bc7-unorm",
            "levels": build_mip_chain(arm_arr),
            "output": out_arm,
            "preserve_alpha": False,
            "fast": True,
            "writer": "Survival Lab v30 120-SKU ARM Foil Map",
        },
    ]

    ktx2_io.batch_encode_raw_mips(jobs, zstd_level=11)

    d_info = ktx2_io.read_ktx2(out_diff)
    a_info = ktx2_io.read_ktx2(out_arm)
    print(
        f"SKU_ATLAS_KTX2_OK "
        f"diffuse={d_info.width}x{d_info.height} ({out_diff.stat().st_size / 1024:.1f} KB) "
        f"arm={a_info.width}x{a_info.height} ({out_arm.stat().st_size / 1024:.1f} KB)"
    )


if __name__ == "__main__":
    main()
