"""Pack calibrated Poly Haven scans into mipmapped Bevy albedo, normal and ARM textures.

Input layout: <inputs>/<asset>/{Diffuse,nor_gl,arm}.jpg, at the published 1K resolution.
Requires Pillow and Khronos KTX-Software 4.4.2.
"""

import argparse
import json
import shutil
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageOps

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded
from ktx2_io import write_ktx2 as write_ktx2_py

ASSETS = (
    "asphalt_04",
    "concrete_floor_02",
    "grass_ground",
    "forest_floor",
    "brown_mud_dry",
    "sandy_gravel",
    "red_brick_03",
    "roof_tiles",
    "bitumen",
    "box_profile_metal_sheet",
    "wood_floor",
    "terrazzo_tiles",
    "hangar_concrete_floor",
    "dirty_carpet",
    "weathered_plank_siding",
    "exterior_wall_cladding_02",
    "roof_slates_02",
)


def _rgba_mips(image: Image.Image, srgb: bool) -> list[np.ndarray]:
    rgba = np.asarray(image.convert("RGBA"), dtype=np.float32) / 255.0
    if srgb:
        rgb = np.where(rgba[..., :3] <= 0.04045, rgba[..., :3] / 12.92, ((rgba[..., :3] + 0.055) / 1.055) ** 2.4)
    else:
        rgb = rgba[..., :3]
    alpha = rgba[..., 3:4]
    levels: list[np.ndarray] = []
    while True:
        if srgb:
            out_rgb = np.where(rgb <= 0.0031308, rgb * 12.92, 1.055 * np.maximum(rgb, 0.0) ** (1.0 / 2.4) - 0.055)
        else:
            out_rgb = rgb
        merged = np.concatenate((out_rgb, alpha), axis=2)
        levels.append(np.rint(np.clip(merged, 0.0, 1.0) * 255.0).astype(np.uint8))
        h, w = rgb.shape[:2]
        if h == 1 and w == 1:
            return levels
        nh, nw = max(1, h // 2), max(1, w // 2)
        rgb = rgb.reshape(nh, 2 if h > 1 else 1, nw, 2 if w > 1 else 1, 3).mean(axis=(1, 3))
        alpha = alpha.reshape(nh, 2 if h > 1 else 1, nw, 2 if w > 1 else 1, 1).mean(axis=(1, 3))


def _emit_ktx2(ktx: str | None, src_image: Path, image_obj: Image.Image, dst: Path, srgb: bool) -> None:
    if ktx and shutil.which(ktx):
        args = [
            str(ktx),
            "create",
            "--format",
            "R8G8B8A8_SRGB" if srgb else "R8G8B8A8_UNORM",
            "--assign-tf",
            "srgb" if srgb else "linear",
            "--generate-mipmap",
            "--mipmap-wrap",
            "wrap",
            "--zstd",
            "12",
        ]
        run_bounded([*args, str(src_image), str(dst)], timeout_s=120, check=True)
    else:
        write_ktx2_py(dst, _rgba_mips(image_obj, srgb), srgb, writer=b"Survival Lab outdoor surface packer")


def pack(inputs, output, ktx):
    output.mkdir(parents=True, exist_ok=True)
    sources = []
    with tempfile.TemporaryDirectory() as temp:
        image = Path(temp) / "source.png"
        for asset in ASSETS:
            metadata = json.loads((inputs / asset / "source.json").read_text())
            sources.append(metadata)
            for channel in ("Diffuse", "nor_gl", "arm"):
                with Image.open(inputs / asset / (channel + ".jpg")) as source:
                    tile = source.convert("RGB")
                    if asset == "bitumen":
                        # A four-metre roll cut from the 20m survey. Mirror the cut
                        # edges into an eight-metre repeating sheet.
                        tile = tile.crop((0, 0, 205, 205))
                        expanded = Image.new("RGB", (410, 410))
                        mirrored = ImageOps.mirror(tile)
                        if channel == "nor_gl":
                            red, green, blue = mirrored.split()
                            mirrored = Image.merge(
                                "RGB", (ImageOps.invert(red), green, blue)
                            )
                        expanded.paste(tile, (0, 0))
                        expanded.paste(mirrored, (205, 0))
                        bottom = ImageOps.flip(expanded.crop((0, 0, 410, 205)))
                        if channel == "nor_gl":
                            red, green, blue = bottom.split()
                            bottom = Image.merge(
                                "RGB", (red, ImageOps.invert(green), blue)
                            )
                        expanded.paste(bottom, (0, 205))
                        tile = expanded
                    if channel == "Diffuse" and asset in (
                        "box_profile_metal_sheet",
                        "roof_tiles",
                        "weathered_plank_siding",
                        "roof_slates_02",
                    ):
                        # Retain material wear while the building supplies the paint.
                        tile = ImageOps.grayscale(tile).convert("RGB")
                    if channel == "Diffuse":
                        rgb = np.array(tile, dtype=np.float32)
                        # Carry photographic microcontrast over the calibrated kit albedo.
                        # Soft per-channel normalization keeps wet banks continuous.
                        averages = rgb.mean(axis=(0, 1))
                        strength = {
                            "concrete_floor_02": 0.64,
                            "sandy_gravel": 0.78,
                        }.get(asset, 0.94)
                        balanced = 185 + strength * 185 * (rgb - averages) / np.maximum(
                            averages, 50
                        )
                        if asset == "forest_floor":
                            balanced += (rgb - rgb.mean(axis=2, keepdims=True)) * 0.36
                        tile = Image.fromarray(
                            np.clip(balanced, 0, 255).astype("uint8")
                        )
                    resized = tile.resize((512, 512), Image.Resampling.LANCZOS)
                    resized.save(image)
                srgb = channel == "Diffuse"
                _emit_ktx2(ktx, image, resized, output / f"{asset}-{channel}.ktx2", srgb)
        # A four-metre periodic height field for low wind on rivers and ponds.
        y, x = np.mgrid[0:256, 0:256] * (2 * np.pi / 256)
        slope_x = np.zeros_like(x)
        slope_y = np.zeros_like(x)
        for fx, fy, amplitude, phase in [
            (6, 2, 0.023, 1.2),
            (4, -3, 0.014, 2.1),
            (11, 4, 0.006, 0.3),
        ]:
            v = amplitude * np.cos(
                fx * x + fy * y + phase + 0.95 * np.sin(y) + 0.5 * np.sin(2 * x - y)
            )
            slope_x += (fx + np.cos(2 * x - y)) * v
            slope_y += (fy + 0.95 * np.cos(y) - 0.5 * np.cos(2 * x - y)) * v
        normal = np.stack((-slope_x, slope_y, np.ones_like(x)), axis=2)
        normal /= np.linalg.norm(normal, axis=2, keepdims=True)
        water_img = Image.fromarray(np.round((normal * 0.5 + 0.5) * 255).astype("uint8"))
        water_img.save(image)
        _emit_ktx2(ktx, image, water_img, output / "water-nor_gl.ktx2", False)
    # Soft, overlapping wisps leave the pressure vent at a working kettle.
    y, x = np.mgrid[-1:1:128j, -1:1:128j]
    envelope = np.maximum(0, 1 - x * x - y * y) ** 2
    wisps = (
        0.54
        + 0.18 * np.sin(5 * x + 7 * y)
        + 0.17 * np.cos(7 * y - 3 * x)
        + 0.08 * np.sin(13 * x + 9 * y)
    )
    rgba = np.empty((128, 128, 4), dtype="uint8")
    rgba[:, :, :3] = (218, 226, 222)
    rgba[:, :, 3] = np.clip(156 * envelope * wisps, 0, 255).astype("uint8")
    Image.fromarray(rgba).save(output / "kettle-vapour.png")
    (output / "sources.json").write_text(
        json.dumps(sources, indent=2) + "\n", encoding="utf8"
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("inputs", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--ktx", default="ktx")
    args = cli.parse_args()
    pack(args.inputs, args.output, args.ktx)
