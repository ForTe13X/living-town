"""Bake original, seamless industrial hardstand PBR textures in metres.

The diffuse channel is sRGB. The normal channel follows the existing yard UVs
and the packed linear channel carries occlusion, roughness and zero metalness.
All noise and fragment placement wrap around the same texture period.
"""

from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np
from PIL import Image

from build_ground_soils import (
    SIZE, linear_to_srgb, local_patch, material_levels, noise, srgb_to_linear, write_ktx2,
)


ROOT = Path(__file__).resolve().parents[2]
GRADED_PERIOD = 2.0
CONCRETE_PERIOD = 2.5
DRAIN_PERIOD = 1.45


def rgb(r, g, b):
    return np.array([r, g, b], dtype=np.float32)


def smoothstep(low, high, value):
    part = np.clip((value - low) / (high - low), 0., 1.)
    return part * part * (3. - 2. * part)


def broken_edge(rng, u, v):
    """An irregular convex chip with independent fracture planes."""
    planes = int(rng.integers(5, 8))
    angles = 2. * np.pi * np.arange(planes) / planes + rng.uniform(-.25, .25, planes)
    edge = np.ones_like(u + v)
    for angle, setback in zip(angles, rng.uniform(.66, .92, planes), strict=True):
        face = setback - np.cos(angle) * u - np.sin(angle) * v
        edge = np.minimum(face, edge)
    return edge


def grains(rng, material, period, count, size, height_range, pigments, adhesion, worn=None):
    """Expose faceted stone or flush chips through a wrapped gritty substrate."""
    height, colour, roughness = material
    for _ in range(count):
        # The larger stones are sparse even in an open-graded bed.
        diameter = size[0] + (size[1] - size[0]) * rng.random() ** 1.8
        radius = diameter * SIZE / (2 * period)
        centre = rng.uniform(0., SIZE, size=2)
        area, u, v = local_patch(centre, rng.uniform(0., np.pi), radius,
                                 radius * rng.uniform(.58, .99))
        edge = broken_edge(rng, u, v)
        coverage = smoothstep(-.28 / radius, .48 / radius, edge)
        grit = rng.random(edge.shape, dtype=np.float32) - .5
        face_tilt = rng.uniform(-.15, .14) * u + rng.uniform(-.19, .13) * v
        face_break = np.maximum(u + rng.uniform(-.5, .5) * v, 0.) * rng.uniform(.05, .23)
        bevel = smoothstep(0., rng.uniform(.16, .32), edge)
        protrusion = diameter * rng.uniform(*height_range) * (1. + face_tilt - face_break)
        target_height = height[area] * .53 + bevel * (protrusion + diameter * .021 * grit)
        opacity = coverage * adhesion
        if worn is not None:
            opacity *= .40 + .60 * worn[area]
        height[area] += (target_height - height[area]) * opacity

        grain = pigments[int(rng.integers(len(pigments)))] + rng.uniform(-12., 12.)
        cast = rng.uniform(-.5, .5) * 12 * u + rng.uniform(-.5, .5) * 12 * v
        chipped_shade = 12. * (bevel - .64) + 17. * grit + cast
        stone = grain + chipped_shade[..., None]
        colour[area] += (stone - colour[area]) * opacity[..., None]
        roughness[area] += (rng.uniform(.76, .96) - roughness[area]) * opacity


def graded_stone():
    rng = np.random.default_rng(0x0A193EE7)
    variation = .50 * noise(rng, 4) + .31 * noise(rng, 9) + .19 * noise(rng, 24) - .5
    dust = np.clip(.64 * noise(rng, 11) + .36 * noise(rng, 34), 0., 1.)
    grit = noise(rng, 191) - .5
    height = .0011 * variation + .0024 * grit
    colour = rgb(147., 144., 137.) + (23. * variation + 15. * grit)[..., None]
    roughness = .92 + .04 * variation + .026 * grit
    material = height, colour, roughness
    grains(rng, material, GRADED_PERIOD, 5200, (.008, .037), (.045, .15),
           (rgb(142, 140, 130), rgb(163, 159, 147), rgb(124, 127, 124), rgb(170, 167, 159)), .83)
    grains(rng, material, GRADED_PERIOD, 1640, (.032, .111), (.12, .26),
           (rgb(156, 156, 145), rgb(132, 136, 137), rgb(177, 173, 165),
            rgb(191, 184, 164), rgb(128, 126, 119), rgb(166, 162, 145)), .98)
    # Fine dry powder subdues isolated stones in the most compressed patches.
    scuffed = smoothstep(.55, .79, dust) * .26
    colour += (rgb(163, 158, 148) - colour) * scuffed[..., None]
    roughness += scuffed * .039
    return material


def drain_stone():
    rng = np.random.default_rng(0x0D193EE7)
    damp = .55 * noise(rng, 7) + .45 * noise(rng, 16) - .5
    matrix = noise(rng, 155) - .5
    height = .0027 * damp + .0014 * matrix
    colour = rgb(108., 98., 83.) + (30. * damp + 15. * matrix)[..., None]
    roughness = .95 + .019 * damp + .022 * matrix
    material = height, colour, roughness
    grains(rng, material, DRAIN_PERIOD, 1460, (.012, .058), (.14, .28),
           (rgb(127, 119, 110), rgb(155, 141, 116), rgb(109, 101, 88), rgb(167, 156, 137)), .94)
    grains(rng, material, DRAIN_PERIOD, 385, (.058, .168), (.28, .49),
           (rgb(147, 137, 121), rgb(144, 125, 94), rgb(126, 119, 110),
            rgb(176, 161, 134), rgb(117, 106, 91), rgb(162, 150, 138)), 1.)
    return material


def swept_concrete():
    rng = np.random.default_rng(0x0C193EE7)
    weather = .18 * noise(rng, 4) + .27 * noise(rng, 10) + .55 * noise(rng, 23) - .5
    paste = noise(rng, 144) - .5
    wear = smoothstep(-.14, .25, weather + (noise(rng, 14) - .5) * .36)
    axis = (np.arange(SIZE, dtype=np.float32) + .5) / SIZE
    ruts = noise(rng, 17) - .5
    drift = noise(rng, 8) - .5
    sweep = np.sin(2. * np.pi * (83. * axis + 27. * axis[:, None] + 2.7 * drift))
    sweep += .31 * np.sin(2. * np.pi * (169. * axis + 52. * axis[:, None] + 5.4 * drift))
    sweep *= (.21 + smoothstep(-.33, .35, ruts) * .79) * (1. - wear * .34)
    height = .00035 * weather + .00031 * paste + .00032 * sweep
    shade = 31. * weather + 12. * paste + 3.7 * sweep + 5. * wear
    colour = rgb(188., 179., 161.) + shade[..., None]
    roughness = .856 + .076 * weather + .029 * paste + .023 * sweep - .081 * wear
    material = height, colour, roughness
    grains(rng, material, CONCRETE_PERIOD, 3300, (.004, .023), (.002, .017),
           (rgb(164, 153, 138), rgb(211, 200, 179), rgb(155, 150, 140),
            rgb(199, 184, 156), rgb(181, 175, 160)), .62, worn=wear)
    grains(rng, material, CONCRETE_PERIOD, 610, (.015, .049), (.005, .023),
           (rgb(158, 150, 134), rgb(131, 123, 110), rgb(216, 207, 185), rgb(187, 180, 163)),
           .70, worn=wear)

    for _ in range(760):
        radius = rng.uniform(.002, .009) * SIZE / CONCRETE_PERIOD
        area, u, v = local_patch(rng.uniform(0, SIZE, 2), rng.uniform(0., np.pi),
                                 radius, radius * rng.uniform(.60, .94))
        pore = smoothstep(-.04, .7, 1. - u * u - v * v)
        height[area] -= pore * rng.uniform(.00021, .00081)
        colour[area] -= pore[..., None] * rng.uniform(10., 23.)
        roughness[area] += .029 * pore
    return material


def edge_metrics(image):
    """Compare wrapped jumps to regular texel-neighbour jumps on both axes."""
    pixels = image[..., :3].astype(np.int16)
    return [{"wrap": float(np.abs(pixels[0] - pixels[-1]).mean()),
             "interior": float(np.abs(np.diff(pixels, axis=0)).mean())}
            for pixels in (pixels, pixels.transpose(1, 0, 2))]


def preview(folder, name, levels, period):
    albedo = levels["Diffuse"][0][..., :3]
    normal = levels["nor_gl"][0][..., :3].astype(np.float32) / 127.5 - 1.
    packed = levels["arm"][0].astype(np.float32) / 255.
    light = rgb(-.52, -.38, .76)
    light /= np.linalg.norm(light)
    diffuse = .64 + .49 * np.maximum(0., normal @ light)
    lit = srgb_to_linear(albedo / 255.) * (diffuse * (.80 + .20 * packed[..., 0]))[..., None]
    pixels = np.rint(255. * np.clip(linear_to_srgb(lit), 0., 1.)).astype(np.uint8)
    image = Image.fromarray(pixels)
    image.save(folder / f"{name}-detail.png")
    # Display six periods at the approximate projected gameplay resolution.
    width, depth = round(period * 50), round(period * 30)
    tile = image.resize((width, depth), Image.Resampling.LANCZOS)
    board = Image.new("RGB", (6 * width, 6 * depth))
    for row in range(6):
        for col in range(6):
            board.paste(tile, (col * width, row * depth))
    board.save(folder / f"{name}-game-scale.png")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/surfaces")
    parser.add_argument("--preview", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    report = {}
    if args.preview:
        args.preview.mkdir(parents=True, exist_ok=True)
    for name, period, mean, build in [
        ("yard-graded-stone", GRADED_PERIOD, 157., graded_stone),
        ("yard-swept-concrete", CONCRETE_PERIOD, 181., swept_concrete),
        ("yard-drain-stone", DRAIN_PERIOD, 141., drain_stone),
    ]:
        levels = material_levels(*build(), period, albedo_mean=mean)
        edges = {}
        for channel, mipmaps in levels.items():
            path = args.output / f"{name}-{channel}.ktx2"
            write_ktx2(path, mipmaps, channel == "Diffuse", writer=b"Survival Lab industrial hardstands")
            edges[channel] = edge_metrics(mipmaps[0])
            assert all(edge["wrap"] <= 1.7 * edge["interior"] + .2 for edge in edges[channel]), (name, channel)
            print(f"{path.name}  {path.stat().st_size:,} bytes  {len(mipmaps)} mips")
        report[name] = {"period_m": period, "mip_levels": len(levels["Diffuse"]), "edge_jumps": edges}
        if args.preview:
            preview(args.preview, name, levels, period)
    if args.preview:
        (args.preview / "material-fit.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
