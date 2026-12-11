"""Build the three original natural ground materials on a 5 m periodic tile.

Run with the existing NumPy and zstandard dependencies of build_ground_soils.py.
The material uses sRGB diffuse, OpenGL normals and packed linear AO,
roughness and metalness. Each set has ten periodically filtered mip levels.
"""

import argparse
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, material_levels, write_ktx2
from build_grounded_soils import blend_colour, cover, sediment_noise


PERIOD = 5.0
TEXELS = SIZE / PERIOD


def field(rng, octaves):
    return sum(weight * sediment_noise(rng, count) for count, weight in octaves)


def impression(rng, centre, length, width):
    return local_patch(centre, rng.uniform(0, np.pi), length * TEXELS, width * TEXELS)


def dry_loam():
    rng = np.random.default_rng(0x13A44C04)
    packed = field(rng, [(7, .59), (19, .29), (43, .12)])
    dust = field(rng, [(29, .42), (87, .35), (223, .23)])
    powder = cover(packed - .36, .32)
    height = .009 * packed + .004 * dust
    colour = np.array([150, 134, 113], dtype=np.float32) + (
        23 * powder + 28 * (dust - .5)
    )[..., None]
    roughness = .91 + .065 * powder + .025 * (dust - .5)

    # Low compact crumbs and occasional flint project through the worn fines.
    for _ in range(3250):
        centre = rng.uniform(0, SIZE, size=2)
        x, y = centre.astype(int)
        gravel = rng.random() < .07 + .26 * powder[y, x]
        length = rng.uniform(.014, .061) if gravel else rng.uniform(.016, .074)
        area, u, v = impression(rng, centre, length, length * rng.uniform(.54, .92))
        angle = np.arctan2(v, u)
        outline = .79 + .11 * np.sin(3 * angle + rng.uniform(0, 2 * np.pi))
        outline += .06 * np.cos(5 * angle + rng.uniform(0, 2 * np.pi))
        radius = (np.abs(u) ** 3 + np.abs(v) ** 3) ** (1 / 3)
        rim = outline - radius
        stamp = cover(rim, .29 if gravel else .63)
        # Tread rounds the crests while the larger mineral faces stay faceted.
        relief = stamp * np.clip(.73 + .36 * rim + .09 * u - .12 * v, 0, 1)
        height[area] += relief * length * rng.uniform(.09, .23)
        if gravel:
            tint = np.array((171, 157, 136) if rng.random() < .72 else (140, 131, 114))
            tint = tint + rng.uniform(-16, 29) + (8 * u - 4 * v)[..., None]
            blend_colour(colour, area, tint, .94 * stamp)
            roughness[area] += (rng.uniform(.76, .89) - roughness[area]) * stamp
        else:
            colour[area] += (rng.uniform(-12, 16) * stamp)[..., None]
    return height, colour, roughness


def forest_litter():
    rng = np.random.default_rng(0x331A5F3E)
    humus = field(rng, [(10, .60), (39, .29), (102, .11)])
    crumbs = field(rng, [(113, .48), (207, .36), (321, .16)])
    moss = cover(field(rng, [(8, .54), (23, .34), (57, .12)]) - .57, .21)
    height = .009 * humus + .006 * crumbs + .003 * moss
    colour = (
        np.array([126, 105, 86], dtype=np.float32)
        + (40 * (humus - .5) + 29 * (crumbs - .5))[..., None]
        + moss[..., None] * np.array([-15, 16, -9], dtype=np.float32)
    )
    roughness = .87 + .096 * humus - .042 * moss

    palette = np.array([[174, 124, 73], [159, 101, 62], [150, 120, 67],
                        [192, 151, 99], [118, 84, 62], [152, 143, 95]], dtype=np.float32)
    for i in range(2040):
        centre = rng.uniform(0, SIZE, size=2)
        x, y = centre.astype(int)
        if rng.random() > .38 + .62 * humus[y, x]:
            continue
        length = rng.uniform(.033, .087) if i < 1100 else rng.uniform(.015, .037)
        area, u, v = impression(rng, centre, length, length * rng.uniform(.31, .59))
        skew = rng.uniform(-.29, .29)
        bend = v + skew * (u * u - .32)
        rounded = np.maximum(1 - ((u - .04) * 1.02) ** 2, 0) ** .74
        serration = .044 * np.sin((u + .10 * bend) * rng.uniform(15, 27))
        outline = rounded * (.94 + serration) - np.abs(bend)
        rim = np.minimum(outline, .94 - np.abs(u))
        leaf = cover(rim, .19)
        midrib = cover(.095 - np.abs(bend), .085)
        vein = cover(.27 - np.abs(np.sin(12 * (u - .57 * np.abs(bend)))), .20)
        vein *= rounded * (1 - .45 * np.abs(bend))

        # A warped lamina and low curled edges remain readable in the normals.
        curl = .30 + .43 * rounded + .41 * np.abs(bend) + .15 * midrib
        lift = leaf * curl * min(.012, length * .17)
        height[area] += lift
        layer = palette[rng.integers(len(palette))] + (
            rng.uniform(-12, 14) + 13 * bend + 16 * midrib + 7 * vein
        )[..., None]
        blend_colour(colour, area, layer, .95 * leaf)
        roughness[area] += (rng.uniform(.76, .93) - roughness[area]) * leaf

    # Thin broken twigs bridge several leaves, with a dark core and worn rim.
    for _ in range(130):
        centre = rng.uniform(0, SIZE, size=2)
        length = rng.uniform(.043, .122)
        area, u, v = impression(rng, centre, length, length * rng.uniform(.085, .17))
        axis = v + .16 * np.sin(u * 2.9)
        rim = 1 - np.maximum(np.abs(u) + .09 * axis, np.abs(axis) + .42 * u * u)
        twig = cover(rim, .46)
        height[area] += .009 * twig
        wood = np.array([132, 110, 88]) + (rng.uniform(-19, 24) + 12 * axis)[..., None]
        blend_colour(colour, area, wood, .88 * twig)

    return height, colour, roughness


def alluvial_silt():
    rng = np.random.default_rng(0x81A3C856)
    moisture = field(rng, [(7, .57), (18, .32), (42, .11)])
    silt = field(rng, [(35, .56), (97, .29), (223, .15)])
    damp = cover(moisture - .29, .46)
    y, x = np.indices((SIZE, SIZE), dtype=np.float32) / SIZE
    warp = sediment_noise(rng, 9)
    fines = np.sin(2 * np.pi * (3 * x + 8 * y + .81 * warp))
    seams = cover(fines - .38, .59) * cover(silt - .30, .35)
    height = .011 * silt + .006 * (1 - damp) + .0026 * seams
    colour = np.array([145, 141, 130], dtype=np.float32) + (
        (-27 * damp + 17 * (silt - .5) + 11 * seams)[..., None]
        + damp[..., None] * np.array([-6, 0, 6], dtype=np.float32)
    )
    roughness = .89 - .174 * damp + .025 * seams

    # Sparse rounded grains collect on the siltiest strips after the bank dries.
    for _ in range(1570):
        centre = rng.uniform(0, SIZE, size=2)
        x, y = centre.astype(int)
        if rng.random() > .30 + .58 * silt[y, x]:
            continue
        length = rng.uniform(.011, .045)
        area, u, v = impression(rng, centre, length, length * rng.uniform(.52, .95))
        rim = .90 - np.sqrt(u * u + (v + .10 * np.sin(u * 3)) ** 2)
        stone = cover(rim, .54)
        height[area] += length * rng.uniform(.11, .22) * stone
        tone = rng.uniform(140, 192) + 13 * v
        accent = rng.uniform(-5, 8)
        tint = tone[..., None] + np.array([accent + 3, 0, -6])
        blend_colour(colour, area, tint, .86 * stone)
        roughness[area] += (rng.uniform(.72, .88) - roughness[area]) * stone
    return height, colour, roughness


MATERIALS = (
    ("natural-dry-loam", 174.0, dry_loam),
    ("natural-forest-litter", 153.0, forest_litter),
    ("natural-alluvial-silt", 144.0, alluvial_silt),
)


def build(output, preview):
    output.mkdir(parents=True, exist_ok=True)
    if preview:
        from PIL import Image

        preview.mkdir(parents=True, exist_ok=True)
    for name, mean, generate in MATERIALS:
        channels = material_levels(*generate(), PERIOD, albedo_mean=mean)
        for channel, levels in channels.items():
            path = output / f"{name}-{channel}.ktx2"
            write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab natural substrate")
            print(f"{path.name}  {path.stat().st_size:,} bytes  {len(levels)} levels")
            if preview:
                Image.fromarray(levels[0]).save(preview / f"{path.stem}.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    args = parser.parse_args()
    build(args.output, args.preview_dir)


if __name__ == "__main__":
    main()
