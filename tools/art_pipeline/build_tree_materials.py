"""Build original bark and birch leaf maps for the regional tree meshes.

Regenerate with python tools/art_pipeline/build_tree_materials.py.
Requires NumPy, zstandard and Pillow, including for the archived oak image.
"""

import argparse
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from build_ground_soils import (
    SIZE, halve, linear_to_srgb, local_patch, noise, rgba, srgb_to_linear, write_ktx2,
)


def oak_bark():
    rng = np.random.default_rng(573104)
    u, v = np.meshgrid((np.arange(SIZE, dtype=np.float32) + 0.5) / SIZE,
                       (np.arange(SIZE, dtype=np.float32) + 0.5) / SIZE)
    weather = noise(rng, 7)
    fibre = noise(rng, 62)
    grain = noise(rng, 154)
    warped = u + 0.035 * (weather - 0.5) + 0.009 * np.sin(2 * np.pi * (v + u))
    ridges = (0.5 + 0.5 * np.cos(2 * np.pi * (21 * warped + 0.42 * noise(rng, 13))))
    cracks = (0.5 + 0.5 * np.sin(2 * np.pi * (47 * warped + 0.35 * noise(rng, 24)))) ** 6
    plates = ridges ** 0.63
    relief = 0.014 * plates - 0.004 * cracks + 0.0032 * fibre + 0.0011 * grain
    value = 0.50 + 0.14 * (plates - 0.5) - 0.085 * cracks + 0.12 * (fibre - 0.5)
    lichens = np.maximum(0, weather + 0.40 * noise(rng, 20) - 1.03) * 0.63
    rgb = value[..., None] * np.array([1.07, 0.94, 0.79], dtype=np.float32)
    rgb += lichens[..., None] * np.array([0.44, 0.53, 0.36], dtype=np.float32)
    return relief, rgb


def birch_bark():
    rng = np.random.default_rng(87408)
    paper = noise(rng, 11)
    folds = noise(rng, 41)
    grain = noise(rng, 129)
    relief = 0.0025 * paper + 0.0011 * folds + 0.0007 * grain
    value = 0.79 + 0.13 * (paper - 0.5) + 0.08 * (folds - 0.5) + 0.05 * (grain - 0.5)
    rgb = value[..., None] * np.array([1.05, 1.03, 0.94], dtype=np.float32)
    for index in range(175):
        long = rng.uniform(7, 41)
        short = rng.uniform(0.6, 2.3)
        if index % 19 == 0:
            short *= 3.4
        area, u, v = local_patch(rng.uniform(0, SIZE, 2), rng.uniform(-0.09, 0.09), long, short)
        curve = v - 0.18 * np.sin(3.4 * u + index)
        scar = np.clip((1.0 - np.abs(u) ** 3 - np.abs(curve)) * 4, 0, 1)
        lip = np.clip((1.0 - np.abs(u) ** 4 - np.abs(curve - 1.05) * 2) * 2, 0, 1)
        rgb[area] *= 1 - scar[..., None] * rng.uniform(0.43, 0.79)
        rgb[area] += lip[..., None] * 0.043
        relief[area] += 0.0023 * lip - 0.003 * scar
    return relief, rgb


def bark_mips(height, srgb, circumference):
    colour = srgb_to_linear(np.clip(srgb, 0, 1))
    albedo, normals = [], []
    while True:
        side = height.shape[0]
        dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * (side / (2 * circumference))
        dy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) * (side / (2 * 1.8))
        n = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
        n /= np.linalg.norm(n, axis=2, keepdims=True)
        albedo.append(rgba(linear_to_srgb(colour)))
        normals.append(rgba(n * 0.5 + 0.5))
        if side == 1:
            return albedo, normals
        height, colour = halve(height), halve(colour)


def birch_leaf(canvas, rng, origin, direction, length, half_width):
    along = np.array([np.cos(direction), np.sin(direction)])
    across = np.array([-along[1], along[0]])
    radius = length + 1.0
    x0, y0 = np.maximum(np.floor(origin - radius).astype(int), 0)
    x1, y1 = np.minimum(np.ceil(origin + radius).astype(int), SIZE)
    image = canvas[y0:y1, x0:x1]
    points = np.stack(np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5), axis=-1)
    offset = points - origin
    t = offset @ along / length
    s = offset @ across
    p = t.clip(0, 1)
    spine = half_width * 0.16 * np.sin(np.pi * p)
    s -= spine
    shape = (np.sin(np.pi * p ** 0.65) ** 1.1) * (1.0 + 0.08 * np.cos(104 * p))
    edge = np.minimum.reduce((half_width * shape - abs(s), t * length, (1 - t) * length))
    alpha = np.clip(edge + 0.6, 0, 1)
    if not alpha.any():
        return
    cross = abs(s) / half_width
    midrib = np.exp(-(s / 0.59) ** 2) * (1 - p)
    veins = np.maximum(0, np.cos((p - 0.19 * cross) * 41.0)) ** 20 * (1 - cross.clip(0, 1))
    lamina = rng.uniform(0.86, 1.14) + 0.10 * np.sin(np.pi * p) - 0.19 * cross
    lamina += 0.072 * np.sign(s) + 0.06 * rng.random(t.shape)
    pigment = lamina[..., None] * np.array([121, 148, 73], dtype=np.float32)
    pigment += (midrib * 41 + veins * 25)[..., None] * np.array([1.1, 0.8, 0.65])
    source = np.minimum(pigment / 255, 1.0)
    previous_alpha = image[..., 3] * (1 - alpha)
    total_alpha = alpha + previous_alpha
    image[..., :3] = (source * alpha[..., None] + image[..., :3] * previous_alpha[..., None]) / (
        np.maximum(total_alpha, 1e-7)[..., None]
    )
    image[..., 3] = total_alpha


def birch_spray():
    rng = np.random.default_rng(916872)
    trunk = Image.new("RGBA", (SIZE, SIZE))
    draw = ImageDraw.Draw(trunk)
    stem = np.array([[256, 510], [237, 424], [246, 326], [252, 220], [239, 123], [260, 36]])
    for i, (start, end) in enumerate(zip(stem[:-1], stem[1:])):
        draw.line((tuple(start), tuple(end)), fill=(99, 76, 45, 255), width=7 - i)
    leaves = []
    for branch in range(11):
        pos = 4.70 - 0.36 * branch
        index = int(pos)
        base = stem[index] + (pos - index) * (stem[index + 1] - stem[index])
        side = -1 if branch % 2 else 1
        reach = (90 + 81 * np.sin(np.pi * branch / 11)) * rng.uniform(0.83, 1.13)
        tip = base + np.array([side * reach, -rng.uniform(25, 60)])
        elbow = base + (tip - base) * 0.50 + np.array([0, -14])
        def twig(t):
            return (1 - t) ** 2 * base + 2 * t * (1 - t) * elbow + t * t * tip

        draw.line([tuple(twig(t)) for t in np.linspace(0, 1, 12)], fill=(101, 86, 52, 255), width=3)
        for leaf in range(8):
            t = 0.12 + leaf * 0.114
            angle = (-0.78 if leaf % 2 == 0 else 0.68) + rng.uniform(-0.28, 0.28)
            angle = angle if side > 0 else np.pi - angle
            size = rng.uniform(36, 67) * (1.09 - 0.27 * t)
            leaves.append((twig(t), angle, size, rng.uniform(0.23, 0.32) * size))
    for index in range(4):
        leaves.append((stem[-2] + [index * 7 - 9, -index * 23], -1.35 + 0.34 * (index % 2), 49, 14))
    pixels = np.asarray(trunk, dtype=np.float32) / 255
    for leaf in leaves:
        birch_leaf(pixels, rng, *leaf)
    return pixels


def average2(values):
    size = values.shape[0] // 2
    return values.reshape(size, 2, size, 2, -1).mean(axis=(1, 3))


def spray_mips(pixels):
    alpha = pixels[..., 3:4]
    premul = srgb_to_linear(pixels[..., :3]) * alpha
    coverage = float((alpha >= 0.38).mean())
    levels = []
    while True:
        side = alpha.shape[0]
        default = np.array([0.17, 0.22, 0.067], dtype=np.float32)
        rgb = np.divide(premul, alpha, out=np.broadcast_to(default, premul.shape).copy(), where=alpha > 1e-6)
        # Preserve the cutout footprint as blades approach subpixel size.
        low, high = 0.85, 1.6
        if 8 <= side < SIZE:
            for _ in range(10):
                scale = (low + high) * 0.5
                if (alpha * scale >= 0.38).mean() < coverage:
                    low = scale
                else:
                    high = scale
        else:
            high = 1.0
        output = np.concatenate((linear_to_srgb(rgb), alpha * high), axis=2)
        levels.append((output.clip(0, 1) * 255).round().astype(np.uint8))
        if side == 1:
            return levels
        alpha, premul = average2(alpha), average2(premul)


def build(output, oak_source):
    output.mkdir(parents=True, exist_ok=True)
    writer = b"Survival Lab tree material generator"
    for name, make, circumference in (("oak", oak_bark, 1.06), ("birch", birch_bark, 0.74)):
        height, colour = make()
        diffuse, normals = bark_mips(height, colour, circumference)
        write_ktx2(output / f"{name}-bark.ktx2", diffuse, True, writer=writer)
        write_ktx2(output / f"{name}-normal.ktx2", normals, False, writer=writer)
    if oak_source.suffix.lower() == ".ktx2" or (not oak_source.exists() and (output / "woodland-bough-Diffuse.ktx2").exists()):
        from ktx2_io import decode_ktx2_mip0_map
        ktx_path = oak_source if oak_source.suffix.lower() == ".ktx2" else (output / "woodland-bough-Diffuse.ktx2")
        oak = Image.fromarray(decode_ktx2_mip0_map([ktx_path])[ktx_path], mode="RGBA")
    else:
        oak = Image.open(oak_source).convert("RGBA")
    if oak.size != (SIZE, SIZE):
        oak = oak.resize((SIZE, SIZE), Image.Resampling.LANCZOS)
    for name, pixels in (("oak", np.asarray(oak, dtype=np.float32) / 255), ("birch", birch_spray())):
        write_ktx2(output / f"{name}-spray.ktx2", spray_mips(pixels), True, writer=writer)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("assets/kits/vegetation"))
    parser.add_argument(
        "--oak-source",
        type=Path,
        default=Path("assets/kits/vegetation/woodland-bough-Diffuse.ktx2"),
    )
    args = parser.parse_args()
    build(args.output, args.oak_source)
