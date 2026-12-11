"""Build original periodic composition shingles and painted clapboard maps.

Bake at actual metre scale with prefiltered colour, OpenGL normal and packed
AO/roughness/metalness. Requires NumPy and zstandard. Pillow is used only for
the optional normal-camera-scale material swatches.

python tools/art_pipeline/build_residential208_surfaces.py assets/kits/surfaces
"""

import argparse
import json
from pathlib import Path

import numpy as np

from build_door_timber import streaks
from build_ground_soils import (
    SIZE, linear_to_srgb, local_patch, material_levels, noise, srgb_to_linear, write_ktx2,
)
from build_regional_turf import inspect


SHINGLE_REPEAT = 1.28
CLAPBOARD_REPEAT = 1.44
COURSES = 8


def coordinates():
    texel = (np.arange(SIZE, dtype=np.float32) + 0.5) / SIZE
    return texel[None, :], texel[:, None]


def shingles():
    rng = np.random.default_rng(0x208510)
    u, v = coordinates()
    # The rows and tab offsets repeat exactly. Offset each course so its joints
    # fall on the covered portions of the courses above and below.
    y = COURSES * v + 0.014 * (noise(rng, 7) - 0.5)
    row = np.floor(y).astype(np.int32)
    rise = y - row
    row %= COURSES
    stagger = np.array([0.017, 0.143, 0.038, 0.183, 0.073, 0.210, 0.092, 0.230])
    tab_u = 4.0 * (u + stagger[row] + 0.004 * (noise(rng, 12) - 0.5))
    tab = np.floor(tab_u).astype(np.int32)
    joint = tab_u - tab
    tab %= 4
    edge = np.minimum(joint, 1.0 - joint)
    slot = np.exp(-np.square(edge / 0.021)) * np.clip((rise - 0.28) / 0.52, 0.0, 1.0)
    reveal = np.exp(-np.square((rise - 0.028) / 0.098))
    lip = np.exp(-np.square((rise - 0.91) / 0.063))

    granules = rng.random((SIZE, SIZE), dtype=np.float32) - 0.5
    weather = noise(rng, 5) - 0.5
    grit = noise(rng, 151) - 0.5
    pigment = rng.uniform(-8.0, 8.0, (COURSES, 4))[row, tab]
    # Laminated tabs carry a shallow bevel. Stone and binder have independent
    # pigment and height variation so the mineral finish stays matte.
    bevel = np.clip((rise - 0.68) / 0.24, 0.0, 1.0)
    height = 0.0030 * rise + 0.0018 * bevel - 0.0030 * slot
    height += 0.00065 * granules + 0.00036 * grit + 0.00088 * weather
    value = 187.0 + pigment + 25.0 * granules + 14.0 * grit + 13.0 * weather
    value += 7.0 * lip - 29.0 * reveal - 27.0 * slot
    roughness = 0.86 + 0.05 * grit + 0.08 * granules + 0.04 * reveal
    return height, np.repeat(value[..., None], 3, axis=2), roughness


def clapboards():
    rng = np.random.default_rng(0x208C1A)
    u, v = coordinates()
    waviness = noise(rng, 11) - 0.5
    y = COURSES * v + 0.014 * waviness
    row = np.floor(y).astype(np.int32)
    rise = y - row
    row %= COURSES

    # Eight 180 mm exposed faces. The thin top is recessed behind the thick
    # drip edge from the board above. Grain runs continuously along the wall.
    reveal = np.exp(-np.square((rise - 0.025) / 0.085))
    bead = np.exp(-np.square((rise - 0.94) / 0.037))
    drift = v + 0.007 * noise(rng, 7)
    grain = streaks(rng, drift, u, 72, 8)
    fibre = streaks(rng, drift, u, 158, 22)
    bind = noise(rng, 83) - 0.5
    wear = noise(rng, 5) - 0.5
    tone = rng.uniform(-4.2, 4.2, COURSES)[row]

    height = 0.0080 * rise + 0.0014 * bead - 0.0009 * reveal
    height += 0.00043 * grain + 0.00025 * fibre + 0.00036 * bind
    value = 190.0 + tone + 11.0 * grain + 5.0 * fibre + 7.0 * bind + 8.0 * wear
    value += 7.0 * bead - 32.0 * reveal
    roughness = 0.76 + 0.09 * wear + 0.045 * bind + 0.035 * reveal

    # Sparse oval paint sinks above shallow knots. Wrapped patch addressing
    # leaves any knots crossing the texture edge continuous.
    for center in [(92.0, 165.0), (341.0, 291.0), (503.0, 404.0)]:
        area, along, across = local_patch(center, 0.02, 18.0, 5.7)
        knot = np.maximum(0.0, 1.0 - along * along - across * across)**2
        value[area] -= 8.0 * knot
        height[area] -= 0.0008 * knot
        roughness[area] += 0.04 * knot
    return height, np.repeat(value[..., None], 3, axis=2), roughness


def swatch_sheet(path, materials):
    from PIL import Image, ImageDraw

    def lit(levels, index, tint):
        diffuse = srgb_to_linear(levels["Diffuse"][index][..., :3] / 255.0)
        normal = levels["nor_gl"][index][..., :3] / 127.5 - 1.0
        occlusion = levels["arm"][index][..., 0] / 255.0
        light = np.maximum(normal @ np.array([-0.29, -0.53, 0.80]), 0.0)
        rgb = diffuse * (0.44 + 0.56 * light[..., None]) * occlusion[..., None]
        rgb *= 2.06 * srgb_to_linear(np.array(tint))
        return Image.fromarray(np.rint(np.clip(linear_to_srgb(rgb), 0.0, 1.0) * 255.0).astype("uint8"))

    image = Image.new("RGB", (900, 510), "#23292a")
    draw = ImageDraw.Draw(image)
    for row, (name, repeat, levels, tints) in enumerate(materials):
        y = row * 249 + 12
        draw.text((16, y), f"{name} | {repeat:g} m repeat | 40 pixels per metre", fill="#f0eee4")
        pixels = round(repeat * 40)
        mip = round(np.log2(SIZE / pixels))
        for col, tint in enumerate(tints):
            x = col * 295 + 16
            stamp = lit(levels, mip, tint).resize((pixels, pixels), Image.Resampling.LANCZOS)
            for j in range(3):
                for i in range(4):
                    image.paste(stamp, (x + i * pixels, y + 26 + j * pixels))
    image.save(path)


def build(output, preview_dir):
    output.mkdir(parents=True, exist_ok=True)
    specifications = (
        ("shingles", SHINGLE_REPEAT, shingles, ((0.41, 0.45, 0.47), (0.49, 0.37, 0.32), (0.39, 0.44, 0.34))),
        ("clapboard", CLAPBOARD_REPEAT, clapboards, ((0.79, 0.74, 0.62), (0.49, 0.60, 0.47), (0.72, 0.46, 0.36))),
    )
    swatches = []
    report = {}
    for name, repeat, bake, tints in specifications:
        # Use the house tint convention of the other architectural scans.
        levels = material_levels(*bake(), repeat, albedo_mean=185.0)
        hashes = {}
        for channel, mips in levels.items():
            path = output / f"residential208-{name}-{channel}.ktx2"
            srgb = channel == "Diffuse"
            write_ktx2(path, mips, srgb, writer=b"Survival Lab residential siding and shingles")
            hashes[channel] = inspect(path, mips, srgb)
        diffuse = levels["Diffuse"][0][..., 0]
        normals = levels["nor_gl"][0][..., :3] / 127.5 - 1.0
        arm = levels["arm"][0][..., :3]
        assert np.all(arm[..., 2] == 0)
        assert np.all(normals[..., 2] > 0.0)
        assert np.max(np.abs(np.linalg.norm(normals, axis=2) - 1.0)) < 0.012
        report[name] = {
            "repeat_m": repeat,
            "course_exposure_m": round(repeat / COURSES, 3),
            "mip_sizes": [int(m.shape[0]) for m in levels["Diffuse"]],
            "albedo_p05_p50_p95": np.percentile(diffuse, [5, 50, 95]).tolist(),
            "mean_ao": round(float(arm[..., 0].mean() / 255.0), 4),
            "mean_roughness": round(float(arm[..., 1].mean() / 255.0), 4),
            "sha256": hashes,
        }
        swatches.append((name, repeat, levels, tints))
    if preview_dir:
        preview_dir.mkdir(parents=True, exist_ok=True)
        swatch_sheet(preview_dir / "residential-material-swatches.png", swatches)
        (preview_dir / "material-audit.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    print(json.dumps(build(args.output, args.preview_dir), indent=2))


if __name__ == "__main__":
    main()
