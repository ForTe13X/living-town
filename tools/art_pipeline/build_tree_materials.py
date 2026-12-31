"""Build original bark and birch leaf maps for the regional tree meshes.

For the game material run python tools/art_pipeline/compile_assets.py --birch-only.
This script also supports rebuilding the original standalone RGBA8 maps.
Requires NumPy, zstandard and Pillow, including for the archived oak image.
"""

import argparse
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from build_ground_soils import (
    SIZE, halve, linear_to_srgb, local_patch, noise, rgba, srgb_to_linear, write_ktx2,
)
from foliage_mips import spray_from_rgba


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
    x1, y1 = np.minimum(np.ceil(origin + radius).astype(int), canvas.shape[0])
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
    midrib = np.exp(-(s / (0.59 * canvas.shape[0] / 512)) ** 2) * (1 - p)
    veins = np.maximum(0, np.cos((p - 0.19 * cross) * 41.0)) ** 20 * (1 - cross.clip(0, 1))
    lamina = rng.uniform(0.73, 1.22) + 0.11 * np.sin(np.pi * p) - 0.19 * cross
    lamina += 0.085 * np.sign(s) + 0.05 * rng.random(t.shape)
    # Pale new leaves at the ends of darker, sheltered shoots.
    light = 1. - origin[1] / canvas.shape[0]
    pigment = lamina[..., None] * np.array([97 + 30 * light, 133 + 22 * light, 76 - 9 * light])
    pigment += (midrib * 41 + veins * 25)[..., None] * np.array([1.1, 0.8, 0.65])
    source = np.minimum(pigment / 255, 1.0)
    previous_alpha = image[..., 3] * (1 - alpha)
    total_alpha = alpha + previous_alpha
    image[..., :3] = (source * alpha[..., None] + image[..., :3] * previous_alpha[..., None]) / (
        np.maximum(total_alpha, 1e-7)[..., None]
    )
    image[..., 3] = total_alpha


def birch_spray(size=SIZE):
    """One hanging spray in the tree mesh's UV frame, from trunk to twigs.

    Lay out the branches before shading any leaves. Pigment noise consumes a
    different number of samples at different resolutions.
    """
    rng = np.random.default_rng(916872)
    scale = size / 512
    trunk = Image.new("RGBA", (size, size))
    draw = ImageDraw.Draw(trunk)
    leaves = []

    def stroke(points, width, colour=(101, 86, 52, 255)):
        draw.line([tuple(p * scale) for p in points], fill=colour, width=max(1, round(width * scale)))

    def leaf(point, angle, length):
        # Shorten shoots before crossing the sheet edge. Include the
        # leaf's half-width and a border for the filtered cutout.
        dx, dy = np.cos(angle), np.sin(angle)
        x, y = point
        length = min(
            length,
            (x - 54 if dx < 0 else 431 - x) / (abs(dx) + 0.32 * abs(dy)),
            (y - 15 if dy < 0 else 431 - y) / (abs(dy) + 0.32 * abs(dx)),
        )
        if length > 11:
            length *= scale
            leaves.append((point * scale, angle, length, rng.uniform(0.23, 0.32) * length))

    # The main branch enters at the UV stem. Side branches diverge before
    # breaking into pendent shoots, leaving gaps between the terminal fans.
    spine = np.array([[253, 509], [237, 419], [258, 332], [225, 230],
                      [248, 128], [229, 49]], dtype=float)
    for i, pair in enumerate(zip(spine[:-1], spine[1:])):
        stroke(pair, 7 - i, (99, 76, 45, 255))

    def shoot(base, end, width):
        delta = end - base
        along = np.arctan2(delta[1], delta[0])
        bend = rng.uniform(-0.17, 0.17) * np.array([-delta[1], delta[0]])

        def twig(t):
            return base + delta * t + bend * (4 * t * (1 - t))

        stroke((twig(t) for t in np.linspace(0, 1, 10)), width)
        count = max(4, int(np.linalg.norm(delta) / 10))
        for i in range(count):
            t = 0.12 + 0.87 * i / (count - 1)
            angle = along + (-1 if i % 2 else 1) * rng.uniform(0.63, 1.64)
            leaf(twig(t), angle, rng.uniform(24, 42) * (1.19 - 0.36 * t))
        leaf(end, along, rng.uniform(25, 37))
        return twig

    for branch in range(10):
        pos = 1.01 + (branch / 9) * 3.38
        i = int(pos)
        base = spine[i] + (pos - i) * (spine[i + 1] - spine[i])
        side = -1 if branch % 2 else 1
        spread = (78 + 82 * np.sin(np.pi * branch / 9)) * rng.uniform(0.72, 1.12)
        tip = base + np.array([side * spread, -rng.uniform(19, 86)])
        tip = np.clip(tip, [82, 45], [405, 396])
        branch_at = shoot(base, tip, 3)
        for bud in range(5):
            t = 0.08 + 0.78 * (bud + rng.uniform(0, 0.65)) / 5
            start = branch_at(t)
            sweep = rng.uniform(0.62, 1.52) * (-1 if bud % 2 == 0 else 1)
            direction = np.array([side * np.cos(sweep), np.sin(sweep)])
            end = np.clip(start + direction * rng.uniform(39, 81), [74, 39], [412, 406])
            shoot(start, end, 1.75)

    shoot(spine[-2], spine[-1], 2.0)
    pixels = np.asarray(trunk, dtype=np.float32) / 255
    for args in leaves:
        birch_leaf(pixels, rng, *args)
    return pixels


def birch_rgba(size):
    return np.rint(np.clip(birch_spray(size), 0.0, 1.0) * 255.0).astype(np.uint8)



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
    for name, pixels in (("oak", np.asarray(oak)), ("birch", birch_rgba(SIZE))):
        levels = spray_from_rgba(pixels, 0.88, 0.36)
        write_ktx2(output / f"{name}-spray.ktx2", levels["Diffuse"], True, writer=writer)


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
