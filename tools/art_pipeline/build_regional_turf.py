"""Bake original cut turf and mixed pasture into periodic regional PBR tiles.

The layers are generated from noise, leaf contours and stalk fragments. No
images, meshes or presets from third-party libraries enter the bake.
"""

from argparse import ArgumentParser
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
from struct import unpack_from

import numpy as np
import zstandard

from build_ground_soils import SIZE, local_patch, material_levels, noise, write_ktx2
from build_grounded_soils import blend_colour, cover


@dataclass(frozen=True)
class Turf:
    name: str
    period: float
    seed: int
    albedo: float
    foliage: tuple[int, int, int]
    thatch: tuple[int, int, int]
    soil: tuple[int, int, int]
    dry_threshold: float
    blades: int
    blade_length: tuple[float, float]
    blade_width: tuple[float, float]
    relief: float


CUT = Turf("regional-cut-turf", 2.5, 0x6F60DE, 108., (92, 112, 71), (132, 128, 86),
           (121, 108, 81), .24, 13200, (.018, .054), (.0031, .0067), .0019)
PASTURE = Turf("regional-pasture", 5., 0x952C32, 115., (97, 116, 73), (145, 137, 94),
               (133, 119, 96), .40, 17500, (.034, .095), (.0043, .0088), .0028)
LUMA = np.array([.2126, .7152, .0722], dtype=np.float32)
HEADER = b"\xabKTX 20\xbb\r\n\x1a\n"
CHANNELS = ("Diffuse", "nor_gl", "arm")


def mix(base, other, mask):
    return base + (np.asarray(other, dtype=np.float32) - base) * mask[..., None]


def fields(variant):
    rng = np.random.default_rng(variant.seed)
    moisture = .55 * noise(rng, 5) + .30 * noise(rng, 11) + .15 * noise(rng, 31)
    worn = .50 * noise(rng, 9) + .35 * noise(rng, 23) + .15 * noise(rng, 49)
    tuft = .47 * noise(rng, 17) + .35 * noise(rng, 43) + .18 * noise(rng, 112)
    fine = .51 * noise(rng, 139) + .49 * noise(rng, 283)
    exposed_fibres = .49 * moisture + .31 * worn + .20 * tuft
    expose = cover(variant.dry_threshold - exposed_fibres, .115)
    stale = np.clip(.73 - .83 * moisture + .52 * (tuft - .5), 0.15, .77)
    original = np.asarray(variant.foliage, dtype=np.float32)
    colour = mix(original, variant.thatch, stale)
    colour = mix(colour, variant.soil, expose * .84)
    # Decimetre leaf group values stay visible after individual blades mip out.
    pigment = 23. * (moisture - .5) + 28. * (tuft - .5) + 13. * (fine - .5)
    colour = colour + pigment[..., None]
    height = .006 * tuft + .004 * moisture + .0022 * fine - .0032 * expose
    roughness = .88 + .061 * expose + .045 * (stale - .44) + .021 * (fine - .5)
    return height, colour, roughness, expose, tuft, stale


def leaves(variant, height, colour, roughness, expose, tuft, stale):
    rng = np.random.default_rng(variant.seed ^ 0xAEC225)
    texels = SIZE / variant.period
    grass = np.asarray(variant.foliage, dtype=np.float32)
    straw = np.asarray(variant.thatch, dtype=np.float32)
    for _ in range(variant.blades):
        centre = rng.uniform(0, SIZE, size=2)
        x, y = centre.astype(int)
        if rng.random() > (.71 + .29 * tuft[y, x]) * (1. - .88 * expose[y, x]):
            continue
        length = rng.uniform(*variant.blade_length)
        width = rng.uniform(*variant.blade_width)
        heading = rng.uniform(0., np.pi)
        area, u, v = local_patch(centre, heading, length * texels * .5, width * texels)
        blade = v + rng.uniform(-.36, .36) * (u**2 - .35)
        # Thinner tip, wider lamina at the base, then a softened edge footprint.
        reach = np.clip((1. - u) * .74, 0., 1.)
        shape = np.minimum(reach - np.abs(blade), 1. - np.abs(u))
        weight = cover(shape, .46)
        lit = rng.uniform(-14., 22.) + 6. * blade + 9. * (1. - np.abs(blade))
        dry = rng.random() < .27 * stale[y, x] + .64 * expose[y, x]
        layer = (straw if dry else grass) + (lit + (12. * u if dry else -5. * u))[..., None]
        blend_colour(colour, area, layer, weight * (.66 if dry else .80))
        lift = variant.relief * rng.uniform(.54, 1.15) * reach * np.exp(-1.9 * blade**2)
        height[area] += lift * weight
        roughness[area] -= weight * (.015 if dry else .036)


def accents(variant, height, colour, roughness, expose):
    rng = np.random.default_rng(variant.seed ^ 0xCC00D8)
    texels = SIZE / variant.period
    for _ in range(440):
        centre = rng.uniform(0, SIZE, size=2)
        x, y = centre.astype(int)
        if rng.random() > .18 + .64 * expose[y, x]:
            continue
        length = rng.uniform(.022, .085)
        area, u, v = local_patch(centre, rng.uniform(0, np.pi), length * texels * .5,
                                 rng.uniform(.003, .009) * texels)
        contour = np.minimum(1. - np.abs(u), .77 - np.abs(v + .19 * u * u))
        particle = cover(contour, .46)
        opened = np.asarray(variant.thatch, dtype=np.float32) + rng.uniform(2.0, 20.)
        blend_colour(colour, area, opened + (8. * v)[..., None], .79 * particle)
        height[area] += .0014 * particle
        roughness[area] += .044 * particle


def bake(variant):
    height, colour, roughness, expose, tuft, stale = fields(variant)
    leaves(variant, height, colour, roughness, expose, tuft, stale)
    accents(variant, height, colour, roughness, expose)
    levels = material_levels(height, colour, roughness, variant.period, albedo_mean=variant.albedo)
    return levels, expose


def inspect(texture, levels, srgb):
    data = texture.read_bytes()
    fmt, _, w, h, depth, layers, faces, count, compression = unpack_from("<9I", data, 12)
    assert data[:12] == HEADER and (fmt, w, h, depth, layers, faces, count, compression) == (
        43 if srgb else 37, SIZE, SIZE, 0, 0, 1, len(levels), 2,
    ), texture
    decoder = zstandard.ZstdDecompressor()
    for i, expected in enumerate(levels):
        offset, size, uncompressed = unpack_from("<3Q", data, 80 + i * 24)
        actual = decoder.decompress(data[offset:offset + size])
        assert len(actual) == uncompressed and actual == expected.tobytes(), (texture, i)
    return sha256(data).hexdigest()


def map_report(levels, exposed):
    diffuse = levels["Diffuse"][0][..., :3].astype(np.float32)
    luminance = diffuse @ LUMA
    normal = levels["nor_gl"][0][..., :3].astype(np.float32) / 127.5 - 1.
    arm = levels["arm"][0][..., :3]
    assert np.all(arm[..., 2] == 0) and np.all(normal[..., 2] > 0)
    assert np.max(np.abs(np.linalg.norm(normal, axis=-1) - 1.)) < .012

    def edge_ratios(samples):
        across = np.abs(np.diff(samples, axis=1)).mean()
        down = np.abs(np.diff(samples, axis=0)).mean()
        return [
            round(float(np.abs(samples[:, -1] - samples[:, 0]).mean() / across), 3),
            round(float(np.abs(samples[-1] - samples[0]).mean() / down), 3),
        ]

    return {
        "rgb_mean": [round(float(channel), 2) for channel in diffuse.mean(axis=(0, 1))],
        "diffuse_luma_p05_p50_p95": np.round(np.percentile(luminance, [5, 50, 95]), 2).tolist(),
        "foliage_dominant_texels_percent": round(float((diffuse[..., 1] > diffuse[..., 0] + 2).mean()) * 100, 2),
        "visible_soil_breaks_percent": round(float((exposed > .40).mean()) * 100, 2),
        "average_linear_ao": round(float(arm[..., 0].mean() / 255), 4),
        "linear_roughness_mean": round(float(arm[..., 1].mean() / 255), 4),
        "cross_edge_to_internal_diffuse_delta": edge_ratios(diffuse),
    }


def preview(folder, variant, levels):
    from PIL import Image, ImageDraw, ImageFont

    stamp = Image.fromarray(levels["Diffuse"][0][..., :3])
    near = Image.new("RGB", (SIZE * 2, SIZE * 2))
    for y in (0, SIZE):
        for x in (0, SIZE):
            near.paste(stamp, (x, y))
    near.save(folder / f"{variant.name}-2x2.png")
    pixels = round(variant.period * 55.)
    sample = Image.new("RGB", (pixels * 3, pixels * 2 + 35), "#242c25")
    mip = round(np.log2(SIZE / pixels))
    view = Image.fromarray(levels["Diffuse"][mip][..., :3]).resize((pixels, pixels), Image.Resampling.BILINEAR)
    for y in range(2):
        for x in range(3):
            sample.paste(view, (x * pixels, y * pixels + 35))
    draw = ImageDraw.Draw(sample)
    draw.text((9, 8), f"{variant.period:g} m repeat · 55 pixels/m · diffuse only",
              fill="#e2e7df", font=ImageFont.load_default(size=13))
    sample.save(folder / f"{variant.name}-game-scale.png")


def build(output, preview_dir):
    output.mkdir(parents=True, exist_ok=True)
    material_report = {}
    for variant in (CUT, PASTURE):
        levels, exposed = bake(variant)
        record = {"period_m": variant.period, "mips": len(levels["Diffuse"]),
                  "mip_sizes": [level.shape[0] for level in levels["Diffuse"]], **map_report(levels, exposed)}
        hashes = {}
        for channel in CHANNELS:
            path = output / f"{variant.name}-{channel}.ktx2"
            srgb = channel == "Diffuse"
            write_ktx2(path, levels[channel], srgb, writer=b"Survival Lab regional turf")
            hashes[channel] = inspect(path, levels[channel], srgb)
        record["sha256"] = hashes
        material_report[variant.name] = record
        if preview_dir:
            preview_dir.mkdir(parents=True, exist_ok=True)
            preview(preview_dir, variant, levels)
    return material_report


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    report = build(args.output, args.preview_dir)
    payload = json.dumps(report, indent=2) + "\n"
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(payload, encoding="utf-8")
    print(payload, end="")


if __name__ == "__main__":
    main()
