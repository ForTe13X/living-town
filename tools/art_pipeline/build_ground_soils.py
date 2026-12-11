"""Build the original metre-scaled loam and bark mulch PBR maps.

Requires NumPy and zstandard. Pillow is needed only for optional previews.
Regenerate with:
    python tools/art_pipeline/build_ground_soils.py assets/kits/surfaces
"""

import argparse
import os
from pathlib import Path
import struct

import numpy as np
import zstandard


SIZE = int(os.environ.get("ART_BAKER_SIZE", "512"))
LOAM_PERIOD = 3.5
MULCH_PERIOD = 2.4


def noise(rng, waves):
    """Periodic value noise sampled at texel centres."""
    grid = rng.random((waves, waves), dtype=np.float32)
    location = (np.arange(SIZE, dtype=np.float32) + 0.5) * (waves / SIZE)
    cell = np.floor(location).astype(np.int32)
    t = location - cell
    blend = (t * t * t * (10.0 + t * (-15.0 + 6.0 * t))).astype(np.float32)
    next_cell = (cell + 1) % waves
    row = grid[:, cell] * (1.0 - blend) + grid[:, next_cell] * blend
    return row[cell, :] * (1.0 - blend[:, None]) + row[next_cell, :] * blend[:, None]


def local_patch(centre, axis, half_length, half_width):
    """Wrapped indices and coordinates in a fragment's oriented footprint."""
    x, y = centre
    extent = np.hypot(half_length, half_width)
    cols = np.arange(int(np.floor(x - extent)), int(np.ceil(x + extent)) + 1)
    rows = np.arange(int(np.floor(y - extent)), int(np.ceil(y + extent)) + 1)
    dx = (cols.astype(np.float32) + 0.5 - x)[None, :]
    dy = (rows.astype(np.float32) + 0.5 - y)[:, None]
    cosine, sine = np.cos(axis), np.sin(axis)
    u = (cosine * dx + sine * dy) / half_length
    v = (-sine * dx + cosine * dy) / half_width
    return np.ix_(rows % SIZE, cols % SIZE), u, v


def scatter_grit(rng, period, count, height, colour, roughness):
    texels_per_metre = SIZE / period
    for _ in range(count):
        centre = rng.uniform(0, SIZE, size=2)
        size_m = 0.007 + 0.047 * rng.random() ** 2.35
        radius = size_m * texels_per_metre
        area, u, v = local_patch(
            centre, rng.uniform(0.0, np.pi), radius, radius * rng.uniform(0.44, 1.0)
        )
        shear = rng.uniform(-0.22, 0.22)
        contour = np.abs(u) ** 3.0 + np.abs(v + shear * u + 0.11 * np.sin(5 * u)) ** 2.2
        edge = np.clip((1.0 - contour) * 4.0, 0.0, 1.0)
        grain = rng.random(u.shape, dtype=np.float32) - 0.5
        rise = np.sqrt(np.maximum(0.0, 1.0 - contour)) * size_m * rng.uniform(0.13, 0.27)
        warm = rng.uniform(2, 13)
        stone = rng.uniform(143, 201) + grain * 12.0
        height[area] += rise * edge
        colour[area] = colour[area] * (1.0 - edge[..., None]) + (
            stone[..., None] + np.array([warm, 0.0, -warm * 1.6], dtype=np.float32)
        ) * edge[..., None]
        roughness[area] -= edge * rng.uniform(0.025, 0.105)


def seams(rng, waves):
    """Gaps between irregular clods, from periodic displaced cell centres."""
    x, y = np.meshgrid((np.arange(SIZE, dtype=np.float32) + 0.5) * (waves / SIZE),
                       (np.arange(SIZE, dtype=np.float32) + 0.5) * (waves / SIZE))
    for axis in (x, y):
        axis += (noise(rng, waves - 7) - 0.5) * 0.67
        axis += (noise(rng, waves * 2) - 0.5) * 0.31
    cell_x, cell_y = np.floor(x).astype(np.int32), np.floor(y).astype(np.int32)
    points = rng.uniform(0.09, 0.91, (waves, waves, 2)).astype(np.float32)
    first = np.full_like(x, np.inf)
    second = np.full_like(first, np.inf)
    for ny in range(-1, 2):
        for nx in range(-1, 2):
            cx, cy = cell_x + nx, cell_y + ny
            seed = points[cy % waves, cx % waves]
            distance = ((x - cx - seed[..., 0]) ** 2 + (y - cy - seed[..., 1]) ** 2).astype(np.float32)
            second = np.minimum(second, np.maximum(first, distance))
            first = np.minimum(first, distance)
    separation = np.sqrt(second) - np.sqrt(first)
    return np.clip(1.0 - 4.5 * separation, 0.0, 1.0) ** 2


def loam():
    rng = np.random.default_rng(0x8930B153)
    damp = 0.54 * noise(rng, 5) + 0.30 * noise(rng, 11) + 0.16 * noise(rng, 23)
    clumps = 0.40 * noise(rng, 29) + 0.32 * noise(rng, 71) + 0.28 * noise(rng, 113)
    pores = noise(rng, 191)
    crevices = seams(rng, 46) * (0.36 + 0.64 * noise(rng, 24))
    profile = np.clip(2.0 * (clumps - 0.23), 0.0, 1.0)
    height = 0.021 * profile**1.6 + 0.0035 * pores + 0.012 * damp - 0.009 * crevices
    colour = 175.0 + (clumps - 0.5) * 64 + (pores - 0.5) * 30 + (damp - 0.5) * 39
    colour = (colour - crevices * 33)[..., None] + np.array([12.0, 1.0, -10.0], dtype=np.float32)
    roughness = (0.96 - 0.035 * damp - 0.04 * profile).astype(np.float32)
    scatter_grit(rng, LOAM_PERIOD, 930, height, colour, roughness)
    return height, colour, roughness


def mulch():
    rng = np.random.default_rng(0xD8059273)
    texture = 0.33 * noise(rng, 21) + 0.37 * noise(rng, 78) + 0.30 * noise(rng, 151)
    damp = noise(rng, 8)
    height = texture * 0.015 + damp * 0.006
    colour = (160.0 + (texture - 0.5) * 78.0 + (damp - 0.5) * 34)[..., None]
    colour = colour + np.array([12.0, -1.0, -11.0], dtype=np.float32)
    roughness = 0.94 + (texture - 0.5) * 0.07
    scatter_grit(rng, MULCH_PERIOD, 390, height, colour, roughness)

    texels_per_metre = SIZE / MULCH_PERIOD
    for _ in range(2600):
        centre = rng.uniform(0, SIZE, size=2)
        half_m = np.clip(rng.normal(0.030, 0.022), 0.009, 0.081)
        half_length = half_m * texels_per_metre
        half_width = half_length * rng.uniform(0.12, 0.59)
        area, u, v = local_patch(centre, rng.uniform(0.0, np.pi), half_length, half_width)

        split = rng.uniform(-0.3, 0.3)
        bent_v = v + rng.uniform(-0.15, 0.18) * np.sin(u * np.pi) + split * 0.35 * u
        fracture = np.abs(bent_v) + rng.uniform(0.08, 0.44) * u * u + split * u
        tip = np.abs(u) + 0.071 * np.sin(bent_v * 11 + split * 10) + bent_v**4 * 0.12
        rim = 1.0 - np.maximum(tip, fracture)
        edge = np.clip(rim * 6.0, 0.0, 1.0)
        density = rng.uniform(7.0, 31.0)
        fibre = np.sin(bent_v * density + np.sin(u * 8.0) * 0.46)
        fibre += 0.31 * np.sin(bent_v * density * 2.7 + u * 1.7)
        facets = 0.42 + 0.36 * np.clip(rim, 0, 0.75) + 0.15 * bent_v + 0.06 * fibre
        height[area] += edge * np.maximum(facets, 0.0) * min(0.029, half_m * 0.86)
        fleck = rng.normal(0.0, 1.6, fibre.shape)
        # Dark bark, exposed cinnamon faces, and the pale split fibres.
        tone = rng.choice([139, 164, 193, 212, 226], p=[0.15, 0.24, 0.32, 0.22, 0.07])
        wood = tone + rng.uniform(2.4, 7.8) * fibre + fleck + bent_v * rng.uniform(-6, 10)
        warm = rng.uniform(9.5, 24.0)
        rgb = wood[..., None] + np.array([warm, 1.0, -warm * 1.18], dtype=np.float32)
        colour[area] = colour[area] * (1.0 - edge[..., None]) + rgb * edge[..., None]
        roughness[area] += (rng.uniform(0.78, 0.96) - roughness[area]) * edge
    return height, colour, roughness


def srgb_to_linear(srgb):
    return np.where(srgb <= 0.04045, srgb / 12.92, ((srgb + 0.055) / 1.055) ** 2.4)


def linear_to_srgb(linear):
    return np.where(linear <= 0.0031308, linear * 12.92, 1.055 * linear ** (1 / 2.4) - 0.055)


def halve(values):
    """Centred tent sampling with periodic edges, in the working colour space."""
    across = (np.roll(values, 1, axis=1) + 3.0 * values
              + 3.0 * np.roll(values, -1, axis=1) + np.roll(values, -2, axis=1))[:, ::2] / 8.0
    return (np.roll(across, 1, axis=0) + 3.0 * across
            + 3.0 * np.roll(across, -1, axis=0) + np.roll(across, -2, axis=0))[::2] / 8.0


def rgba(rgb, alpha=None):
    if alpha is None:
        alpha = np.ones((*rgb.shape[:2], 1), dtype=np.float32)
    elif alpha.ndim == 2:
        alpha = alpha[..., None]
    return np.rint(np.clip(np.concatenate((rgb, alpha), axis=2), 0.0, 1.0) * 255.0).astype(np.uint8)


def material_levels(height, colour, roughness, period, *, albedo_mean=185.0):
    # Vertex tints already carry the base soil family. Normalize the material
    # around its albedo reference while preserving local contrast and hue.
    luminance = colour @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    colour = np.clip((colour + (albedo_mean - luminance.mean())) / 255.0, 0.0, 1.0)
    colour = srgb_to_linear(colour)
    surrounding = (
        np.roll(height, 2, axis=0) + np.roll(height, -2, axis=0)
        + np.roll(height, 2, axis=1) + np.roll(height, -2, axis=1)
    ) * 0.25
    occlusion = np.clip(0.99 - 22.0 * np.maximum(0.0, surrounding - height), 0.69, 1.0)
    roughness = np.clip(roughness, 0.70, 0.99)
    h_min = float(height.min())
    h_span = max(float(height.max()) - h_min, 1e-5)
    height_norm = np.clip((height - h_min) / h_span, 0.0, 1.0).astype(np.float32)

    # Derive mip0 unit normals in OpenGL (+G = up) tangent space, then downsample
    # unit normals so sub-unit averaged length feeds Toksvig roughness variance.
    gradient_scale = height.shape[0] / (2 * period)
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * gradient_scale
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * gradient_scale
    n_cur = np.stack((-dx, dy, np.ones_like(dx)), axis=2)
    n_cur /= np.linalg.norm(n_cur, axis=2, keepdims=True)
    r_cur = roughness.astype(np.float32)

    levels = {"Diffuse": [], "nor_gl": [], "arm": []}
    while True:
        n_len = np.clip(np.linalg.norm(n_cur, axis=2), 1e-4, 1.0)
        normal = n_cur / n_len[..., None]
        toksvig_var = np.clip((1.0 - n_len) / (2.0 * np.maximum(n_len, 0.25)), 0.0, 0.5)
        r_mip = np.sqrt(np.clip(r_cur * r_cur + toksvig_var, 0.0016, 1.0))
        packed = np.stack((occlusion, r_mip, np.zeros_like(r_mip)), axis=2)
        levels["Diffuse"].append(rgba(linear_to_srgb(colour), height_norm))
        levels["nor_gl"].append(rgba(normal * 0.5 + 0.5))
        levels["arm"].append(rgba(packed))
        if colour.shape[0] == 1:
            return levels
        colour, occlusion, height_norm = (
            halve(values) for values in (colour, occlusion, height_norm)
        )
        # Box-average unit normals to preserve Toksvig variance in |n_cur|
        nh = n_cur.shape[0] // 2
        n_cur = (
            n_cur[0::2, 0::2] + n_cur[0::2, 1::2] + n_cur[1::2, 0::2] + n_cur[1::2, 1::2]
        ) * 0.25
        # Variance-preserving roughness downsample
        r_var = r_cur * r_cur
        r_cur = np.sqrt(
            (r_var[0::2, 0::2] + r_var[0::2, 1::2] + r_var[1::2, 0::2] + r_var[1::2, 1::2]) * 0.25
        )


def rgba8_descriptor(srgb):
    # KTX2 basic descriptor. RGBSDA, BT.709, straight alpha, one RGBA8 texel
    # per block. Qualifier 0x10 keeps alpha linear for the sRGB format.
    header = struct.pack(
        "<IIHH4B4B8B", 92, 0, 2, 88,
        1, 1, 2 if srgb else 1, 0,
        0, 0, 0, 0,
        4, 0, 0, 0, 0, 0, 0, 0,
    )
    return header + b"".join(
        struct.pack("<HBB4BII", 8 * i, 7, channel, 0, 0, 0, 0, 0, 255)
        for i, channel in enumerate((0, 1, 2, 15 | (0x10 if srgb else 0)))
    )


def write_ktx2(path, levels, srgb, *, writer=b"Survival Lab ground soil generator"):
    identifier = b"\xABKTX 20\xBB\r\n\x1A\n"
    descriptor = rgba8_descriptor(srgb)
    dfd_offset = 80 + 24 * len(levels)
    value = b"KTXwriter\0" + writer + b"\0"
    metadata = struct.pack("<I", len(value)) + value + bytes((-len(value)) % 4)
    kvd_offset = dfd_offset + len(descriptor)
    offset = kvd_offset + len(metadata)
    compressor = zstandard.ZstdCompressor(level=12)
    index = [None] * len(levels)
    payload = []
    for level in reversed(range(len(levels))):
        raw = levels[level].tobytes()
        compressed = compressor.compress(raw)
        index[level] = struct.pack("<3Q", offset, len(compressed), len(raw))
        payload.append(compressed)
        offset += len(compressed)
    header = struct.pack(
        "<13I2Q", 43 if srgb else 37, 1, SIZE, SIZE,
        0, 0, 1, len(levels), 2,
        dfd_offset, len(descriptor), kvd_offset, len(metadata), 0, 0,
    )
    path.write_bytes(b"".join([identifier, header, *index, descriptor, metadata, *payload]))


def build(output, preview):
    output.mkdir(parents=True, exist_ok=True)
    for name, period, generate in (
        ("field-loam", LOAM_PERIOD, loam),
        ("garden-mulch", MULCH_PERIOD, mulch),
    ):
        levels = material_levels(*generate(), period)
        for channel, mips in levels.items():
            path = output / f"{name}-{channel}.ktx2"
            write_ktx2(path, mips, channel == "Diffuse")
            print(f"{path.name}  {path.stat().st_size:,} bytes  {len(mips)} levels")
        if preview:
            from PIL import Image

            preview.mkdir(parents=True, exist_ok=True)
            for channel, mips in levels.items():
                Image.fromarray(mips[0]).save(preview / f"{name}-{channel}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
