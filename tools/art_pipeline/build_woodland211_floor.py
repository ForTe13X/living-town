"""Bake the original 5 m woodland floor PBR material with periodic mipmaps.

Requires NumPy and zstandard. An optional swatch also needs Pillow.
    python tools/art_pipeline/build_woodland211_floor.py assets/kits/surfaces
"""
import argparse
import json
from pathlib import Path
from struct import unpack_from

import numpy as np
import zstandard

from build_ground_soils import (
    SIZE, linear_to_srgb, local_patch, material_levels, noise, srgb_to_linear, write_ktx2,
)
from build_grounded_soils import blend_colour, cover
from build_regional_turf import inspect


NAME = "woodland211-floor"
PERIOD = 5.0
TEXELS_PER_METRE = SIZE / PERIOD
LUMA = np.array([0.2126, 0.7152, 0.0722])
LEAF_PIGMENTS = np.array([
    (157, 116, 66),  # tawny
    (131, 80, 47),   # russet
    (122, 96, 57),   # dry umber
    (96, 66, 41),    # decomposed
    (160, 125, 78),  # faded ochre
], dtype=np.float32)


def scatter_leaves(rng, height, colour, roughness):
    leaf_coverage = np.zeros_like(height)
    # An old litter stain sits below the loose leaves. The elliptical windrows
    # carry related pigments and share a loose orientation at camera distance.
    patches = []
    for _ in range(27):
        centre = rng.uniform(0, SIZE, size=2)
        axis = rng.uniform(0.0, 2 * np.pi)
        radius = rng.uniform(0.26, 0.57) * TEXELS_PER_METRE
        width = radius * rng.uniform(0.42, 0.87)
        patches.append((centre, axis, radius, width))
        area, u, v = local_patch(centre, axis, radius, width)
        edge = 1.0 - np.hypot(u, v)
        edge += 0.11 * np.sin(8.4 * u + 2.3 * v) * np.cos(4.2 * v)
        weathered = cover(edge, 0.65)
        blend_colour(colour, area, np.array([112, 79, 51]), 0.59 * weathered)
        height[area] += 0.007 * weathered

    def lay_leaf(centre, axis, pigment):
        half_length = rng.uniform(0.037, 0.090) * TEXELS_PER_METRE
        half_width = half_length * rng.uniform(0.35, 0.69)
        area, u, v = local_patch(centre, axis, half_length, half_width)
        bend = rng.uniform(-0.23, 0.23)
        cross = v - bend * (1.0 - u * u)
        # Tapered oval and occasionally lobed outlines share curled rims and a
        # lighter central vein. Geometry and age-dependent pigment stay separate.
        taper = np.maximum(0.0, 1.0 - u * u) ** 0.65
        lobes = rng.uniform(0.018, 0.18) * np.sin(rng.uniform(9.0, 16.0) * u)
        rim = taper * (1.0 + lobes) - np.abs(cross)
        edge = cover(rim, 0.29)
        vein = np.exp(-((cross - 0.028 * np.sin(6.0 * u)) / 0.095) ** 2)
        ribs = np.exp(-(np.sin(10.0 * (u - 0.47 * np.abs(cross))) / 0.33) ** 2)
        mottling = np.sin(8.4 * u + 3.5 * cross) * np.sin(12.8 * cross - 2.4 * u)
        shading = 0.88 + 0.10 * mottling + 0.14 * vein + 0.07 * ribs
        rim_curl = np.maximum(0.0, np.abs(cross) - 0.36) ** 1.4
        height[area] += (0.0018 + 0.007 * rim_curl + 0.0015 * vein) * edge
        blend_colour(colour, area, shading[..., None] * pigment, edge)
        roughness[area] += (rng.uniform(0.75, 0.92) - roughness[area]) * edge
        leaf_coverage[area] += (1.0 - leaf_coverage[area]) * edge

    for _ in range(340):
        lay_leaf(rng.uniform(0, SIZE, size=2), rng.uniform(0.0, 2 * np.pi),
                 LEAF_PIGMENTS[rng.integers(len(LEAF_PIGMENTS))])
    for centre, axis, radius, width in patches:
        basis = np.array([[np.cos(axis), np.sin(axis)], [-np.sin(axis), np.cos(axis)]])
        autumn = LEAF_PIGMENTS[rng.integers(len(LEAF_PIGMENTS))]
        for _ in range(rng.integers(28, 53)):
            local = np.clip(rng.normal(0, 0.48, size=2), -1.0, 1.0)
            offset = (local * [radius, width]) @ basis
            individual = LEAF_PIGMENTS[rng.integers(len(LEAF_PIGMENTS))]
            lay_leaf(centre + offset, axis + rng.uniform(-2.1, 2.1),
                     0.55 * autumn + 0.45 * individual)
    return leaf_coverage


def scatter_twigs(rng, height, colour, roughness, leaf_coverage):
    twig_coverage = np.zeros_like(height)
    for _ in range(82):
        centre = rng.uniform(0, SIZE, size=2)
        half_length = rng.uniform(0.066, 0.235) * TEXELS_PER_METRE
        half_width = rng.uniform(0.006, 0.015) * TEXELS_PER_METRE
        area, u, v = local_patch(centre, rng.uniform(0, 2 * np.pi), half_length, half_width)
        centreline = rng.uniform(0.13, 0.44) * np.sin(2.5 * u + rng.uniform(0.0, 4.0))
        cross = v - centreline
        rim = 1.0 - np.abs(cross) - 0.40 * u
        longitudinal = cover(1.0 - np.abs(u), 0.16)
        edge = cover(rim, 0.67) * longitudinal
        crown = cover(rim, 1.35)
        bands = 0.07 * np.cos(16.0 * u + 2.7 * cross) + 0.055 * np.sin(22.0 * cross)
        brightness = 0.74 + 0.51 * crown + bands
        wood = np.array([123, 85, 58]) * rng.uniform(0.70, 1.0)
        height[area] += (0.003 + 0.010 * crown) * edge
        blend_colour(colour, area, brightness[..., None] * wood, edge)
        roughness[area] += (0.88 - roughness[area]) * edge
        twig_coverage[area] += (1.0 - twig_coverage[area]) * edge
        leaf_coverage[area] *= 1.0 - edge
    return twig_coverage


def bake():
    # Independent pigment, micro-relief and surface finish follow the material
    # decomposition observed in Sanctus Dirt. The patterns are original.
    soil_rng = np.random.default_rng(211_510)
    broad = noise(soil_rng, 5)
    damp = noise(soil_rng, 11)
    crumbs = noise(soil_rng, 49)
    grit = noise(soil_rng, 151)
    pores = noise(soil_rng, 235)
    dry = 0.54 * broad + 0.29 * damp + 0.17 * crumbs
    humus = np.array([52, 38, 30]) + dry[..., None] * np.array([53, 44, 33])
    colour = humus + (grit - 0.5)[..., None] * 20.0 + (pores - 0.5)[..., None] * 8.0
    height = 0.012 * damp + 0.0045 * crumbs + 0.0025 * grit + 0.0008 * pores
    roughness = 0.86 + 0.09 * dry + 0.04 * (grit - 0.5)

    moss_rim = 0.56 * (1.0 - damp) + 0.44 * noise(soil_rng, 13)
    moss_rim += 0.115 * (crumbs - 0.5)
    moss = cover(moss_rim - 0.65, 0.18) * 0.86
    moss_tips = 0.48 * crumbs + 0.38 * grit + 0.14 * pores
    moss_colour = np.array([59, 66, 35]) + moss_tips[..., None] * np.array([42, 46, 26])
    colour += (moss_colour - colour) * moss[..., None]
    height += moss * (0.0035 + 0.006 * moss_tips)
    roughness += (0.93 - roughness) * moss

    leaf_coverage = scatter_leaves(np.random.default_rng(211_512), height, colour, roughness)
    twig_coverage = scatter_twigs(np.random.default_rng(211_513), height, colour, roughness, leaf_coverage)
    levels = material_levels(height, colour, roughness, PERIOD, albedo_mean=100.0)
    visible_moss = moss * (1.0 - leaf_coverage) * (1.0 - twig_coverage)
    return levels, height, {
        "loose_leaf_coverage_pct": round(float(np.mean(leaf_coverage) * 100), 2),
        "twig_coverage_pct": round(float(np.mean(twig_coverage) * 100), 2),
        "moss_visible_contribution_pct": round(float(np.mean(visible_moss) * 100), 2),
        "moss_visible_strongest_pct": round(float(np.mean(visible_moss > 0.25) * 100), 2),
    }


def read_reference(directory, channels):
    decoder = zstandard.ZstdDecompressor()
    old = {}
    for channel in channels:
        data = (directory / f"natural-forest-litter-{channel}.ktx2").read_bytes()
        width, _, _, _, _, count = unpack_from("<6I", data, 20)
        old[channel] = []
        for mip in range(count):
            start, length, _ = unpack_from("<3Q", data, 80 + mip * 24)
            pixels = decoder.decompress(data[start:start + length])
            axis = max(1, width >> mip)
            old[channel].append(np.frombuffer(pixels, dtype=np.uint8).reshape(axis, axis, 4))
    return old


def sample_level(tile, u, v, *, srgb):
    size = tile.shape[0]
    x = u * size - 0.5
    y = v * size - 0.5
    col = np.floor(x).astype(np.int32)
    row = np.floor(y).astype(np.int32)
    fx, fy = (x - col)[..., None], (y - row)[..., None]
    samples = tile[..., :3] / 255.0
    if srgb:
        samples = srgb_to_linear(samples)
    top = samples[row % size, col % size] * (1.0 - fx) + samples[row % size, (col + 1) % size] * fx
    bottom = samples[(row + 1) % size, col % size] * (1.0 - fx) + samples[(row + 1) % size, (col + 1) % size] * fx
    return top * (1.0 - fy) + bottom * fy


def sample_ground(levels, u, v, lod):
    index = int(lod)
    t = lod - index
    diffuse, normal, arm = (
        (1.0 - t) * sample_level(levels[channel][index], u, v, srgb=channel == "Diffuse") +
        t * sample_level(levels[channel][index + 1], u, v, srgb=channel == "Diffuse")
        for channel in ("Diffuse", "nor_gl", "arm")
    )
    return diffuse, normal * 2.0 - 1.0, arm[..., 0]


def make_swatch(path, levels, old=None):
    from PIL import Image, ImageDraw

    # Match the default 900-pixel orthographic game frame, including terrain
    # foreshortening. Use one common lighting model for both swatches.
    width, height = 448, 300
    screen_x, screen_y = np.meshgrid(np.arange(width), np.arange(height))
    height_metres = 16.0 * 1.15
    pixels_per_metre = 900.0 / height_metres
    camera = np.array([36.0, 43.0, 40.0])
    camera /= np.linalg.norm(camera)
    ground_z = np.array([camera[0], camera[2]])
    ground_z /= np.linalg.norm(ground_z)
    ground_x = np.array([ground_z[1], -ground_z[0]])
    horizontal = (screen_x - width * 0.5) / pixels_per_metre
    depth = (screen_y - height * 0.5) / (pixels_per_metre * camera[1])
    world = horizontal[..., None] * ground_x + depth[..., None] * ground_z
    uv = world / PERIOD + np.array([0.19, 0.37])
    lod = np.log2(TEXELS_PER_METRE / (pixels_per_metre * camera[1]))
    light = np.array([-0.46, -0.44, 0.77])
    light /= np.linalg.norm(light)
    shade = 0.47 + 0.53 * cover((0.94 * screen_x + 0.58 * screen_y) / width - 0.14, 0.64)
    names = [("Woodland v211", levels)]
    if old is not None:
        names.insert(0, ("Forest litter through v210", old))
    panel = Image.new("RGB", (width * len(names), height + 52), "white")
    text_draw = ImageDraw.Draw(panel)
    for index, (name, source) in enumerate(names):
        diffuse, normal, ao = sample_ground(source, uv[..., 0], uv[..., 1], lod)
        influence = np.maximum(0.0, normal @ light)
        lighting = ((0.68 + 0.55 * influence) * shade * ao)[..., None]
        values = linear_to_srgb(np.clip(diffuse * lighting, 0, 1))
        panel.paste(Image.fromarray(np.rint(values * 255).astype(np.uint8)), (index * width, 26))
        text_draw.text((index * width + 8, 6), name, fill="black")
    text_draw.text((8, height + 32), "900 px play-camera scale / shared lighting and mip filtering / texture-only CPU swatch", fill="black")
    panel.save(path)
    return round(float(lod), 3)


def data_report(levels, height):
    report = {}
    for mip in (0, 2, 4):
        texture = levels["Diffuse"][mip][..., :3]
        luma = texture @ LUMA
        report[str(mip)] = {
            "rgb_mean": np.round(texture.mean(axis=(0, 1)), 2).tolist(),
            "luma_p05_p50_p95": np.round(np.percentile(luma, (5, 50, 95)), 2).tolist(),
            "luma_sd": round(float(luma.std()), 2),
            "border_to_interior_step_ratio": [
                round(float(np.mean(np.abs(luma.take(0, axis) - luma.take(-1, axis)))
                            / np.mean(np.abs(np.diff(luma, axis=axis)))), 3)
                for axis in (0, 1)
            ],
        }
    normal = levels["nor_gl"][0][..., :3] / 127.5 - 1.0
    arm = levels["arm"][0][..., :3] / 255.0
    assert np.all(normal[..., 2] > 0) and np.all(arm[..., 2] == 0)
    assert np.max(np.abs(np.linalg.norm(normal, axis=2) - 1.0)) < 0.01
    report["normal_max_slope_degrees"] = round(float(np.rad2deg(np.arccos(normal[..., 2].min()))), 2)
    report["linear_ao_p05_p50_p95"] = np.round(np.percentile(arm[..., 0], (5, 50, 95)), 3).tolist()
    report["roughness_p05_p50_p95"] = np.round(np.percentile(arm[..., 1], (5, 50, 95)), 3).tolist()
    if height is not None:
        report["relief_p05_p50_p95_mm"] = np.round(np.percentile(height, (5, 50, 95)) * 1000, 2).tolist()
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    parser.add_argument("--reference-dir", type=Path, help="Optional directory with v210 litter maps")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    levels, height, coverage = bake()
    receipts = {}
    for channel, mips in levels.items():
        assert [mip.shape for mip in mips] == [(SIZE >> i, SIZE >> i, 4) for i in range(10)]
        path = args.output / f"{NAME}-{channel}.ktx2"
        srgb = channel == "Diffuse"
        write_ktx2(path, mips, srgb, writer=b"Survival Lab woodland floor generator")
        receipts[path.name] = {
            "sha256": inspect(path, mips, srgb),
            "bytes": path.stat().st_size,
            "mips": len(mips),
        }
        print(f"{path.name}  {path.stat().st_size:,} bytes  {len(mips)} levels")
    if args.preview_dir:
        args.preview_dir.mkdir(parents=True, exist_ok=True)
        old = read_reference(args.reference_dir, levels) if args.reference_dir else None
        lod = make_swatch(args.preview_dir / "woodland-floor-camera-swatch.png", levels, old)
        report = {
            "uv_period_metres": PERIOD,
            "dependencies": {"numpy": np.__version__, "zstandard": zstandard.__version__},
            "approximated_camera_mip": lod,
            "maps": receipts,
            "woodland211": data_report(levels, height),
            "bake_coverage": coverage,
        }
        if old is not None:
            report["forest_litter_v210"] = data_report(old, None)
        (args.preview_dir / "woodland-floor-audit.json").write_text(
            json.dumps(report, indent=2) + "\n", encoding="utf-8"
        )


if __name__ == "__main__":
    main()
