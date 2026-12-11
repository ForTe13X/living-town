"""Bake original, periodic library surfaces in the regional metre-scale UV frame."""

from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from build_ground_soils import (
    SIZE, halve, linear_to_srgb, local_patch, noise, rgba, srgb_to_linear, write_ktx2,
)


ROOT = Path(__file__).resolve().parents[2]
OAK_PERIOD = 2.40
LINOLEUM_PERIOD = 1.60


def rounded_edge(distance, width):
    t = np.clip(distance / width, 0., 1.)
    return t * t * (3. - 2. * t)


def oak_rays(rng, tone, seam):
    """Medullary rays break the longitudinal grain on the sealed plank face."""
    for _ in range(960):
        size = rng.uniform(.006, .019)
        length = size * SIZE / OAK_PERIOD
        area, u, v = local_patch(rng.uniform(0, SIZE, size=2), rng.uniform(-.26, .26),
                                 length, length * rng.uniform(.22, .38))
        bend = v + rng.uniform(-.24, .24) * u * u
        ray = np.clip((1. - u * u - bend * bend) * 1.35, 0., 1.)
        tone[area] += rng.uniform(3.8, 10.4) * ray * seam[area]


def reading_oak():
    rng = np.random.default_rng(138301)
    axis = (np.arange(SIZE, dtype=np.float32) + .5) / SIZE
    courses = 18
    course = (axis * courses).astype(int)
    u = (axis * courses % 1.)[None, :]
    along = (axis[:, None] + rng.uniform(0., 1., size=courses)[course]) % 1.
    first = rng.uniform(.24, .35, size=courses)[course]
    second = rng.uniform(.61, .76, size=courses)[course]
    segment = (along >= first).astype(int) + (along >= second).astype(int)
    boards = rng.uniform(-1., 1., size=(3, courses, 5))[segment, course]
    grade, ripple, grain_phase, timber, lippage = np.moveaxis(boards, 2, 0)
    end_distance = np.minimum.reduce([along, 1. - along, abs(along - first), abs(along - second)])
    side_distance = np.minimum(u, 1. - u) / courses
    joint = rounded_edge(np.minimum(end_distance, side_distance) * OAK_PERIOD, .0065)

    # Long winterwood stripes with a subdued, occasional ray shimmer.
    curl = np.sin(2 * np.pi * along + ripple * 3.1) * .60
    growth = (np.sin(2 * np.pi * (4.65 * u + .54 * along) + curl + grain_phase * 5.8)
              + .41 * np.sin(2 * np.pi * (9.62 * u - .25 * along) - curl + grain_phase * 3.3))
    pores = np.sin(2 * np.pi * (12.9 * u + .11 * along) + .41 * growth + timber * 4.8)
    abrasion = noise(rng, 82) - .5
    polish = noise(rng, 9) - .5
    tone = 7.6 * grade + 3.6 * timber + 4.25 * growth + 2.75 * pores + 2.3 * abrasion
    oak_rays(rng, tone, joint)
    colour = np.array([198., 170., 137.]) + tone[..., None] * np.array([1., .97, .81])
    colour -= (1. - joint)[..., None] * [33., 37., 35.]
    height = .00115 * joint + .00015 * (lippage * joint) + .00011 * growth + .000044 * pores
    roughness = .53 + .05 * polish + .022 * growth + .09 * (1. - joint)
    return height, colour, roughness


def stair_lino():
    rng = np.random.default_rng(138617)
    base = (noise(rng, 5) * .53 + noise(rng, 17) * .32 + noise(rng, 51) * .15) - .5
    aggregate = noise(rng, 156) - .5
    axis = (np.arange(SIZE, dtype=np.float32) + .5) / SIZE
    marbling = np.sin(2. * np.pi * (2 * axis[:, None] + axis + .83 * base))
    cloud = 7.8 * base + 1.4 * marbling + 4.6 * aggregate
    colour = np.array([202., 193., 176.]) + cloud[..., None]
    height = .00018 * aggregate + .00012 * base
    roughness = .652 + .034 * aggregate + .051 * base
    pigments = [(184, 173, 155), (167, 161, 145), (205, 196, 178),
                (161, 153, 137), (185, 168, 147), (218, 210, 191)]
    for _ in range(3750):
        size = .0017 + rng.random() ** 2.7 * .0078
        length = size * SIZE / LINOLEUM_PERIOD
        area, u, v = local_patch(rng.uniform(0, SIZE, size=2), rng.uniform(0., np.pi),
                                 length, length * rng.uniform(.46, .95))
        skew = rng.uniform(-.22, .22)
        shape = np.maximum(abs(u), abs(v + skew * u) + .24 * abs(u))
        weight = np.clip((.97 - shape) * 2.2, 0., 1.) * rng.uniform(.33, .75)
        colour[area] += (pigments[rng.integers(len(pigments))] - colour[area]) * weight[..., None]
        # Through-body flecks are nearly flush in this smooth rolled sheet.
        height[area] -= rng.uniform(.000014, .000083) * weight
        roughness[area] += .029 * weight
    return height, colour, roughness


def mips(height, colour, roughness, period):
    colour = srgb_to_linear(np.clip(colour / 255., 0., 1.))
    raised = (np.roll(height, 1, axis=0) + np.roll(height, -1, axis=0)
              + np.roll(height, 1, axis=1) + np.roll(height, -1, axis=1)) / 4.
    ambient = np.clip(.995 - 51. * np.maximum(raised - height, 0.), .925, .995)
    baked = {"Diffuse": [], "nor_gl": [], "arm": []}
    while True:
        rate = height.shape[0] / (2 * period)
        slope_x = (np.roll(height, 1, axis=1) - np.roll(height, -1, axis=1)) * rate
        slope_y = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * rate
        direction = np.stack((slope_x, slope_y, np.ones_like(height)), axis=2)
        direction /= np.linalg.norm(direction, axis=2, keepdims=True)
        packed = np.stack((ambient, roughness, np.zeros_like(roughness)), axis=2)
        baked["Diffuse"].append(rgba(linear_to_srgb(colour)))
        baked["nor_gl"].append(rgba(.5 + .5 * direction))
        baked["arm"].append(rgba(packed))
        if height.shape[0] == 1:
            return baked
        height, colour, roughness, ambient = map(halve, (height, colour, roughness, ambient))


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/surfaces")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for name, period, material in (
        ("library138-reading-oak", OAK_PERIOD, reading_oak),
        ("library138-stair-linoleum", LINOLEUM_PERIOD, stair_lino),
    ):
        for channel, levels in mips(*material(), period).items():
            path = args.output / f"{name}-{channel}.ktx2"
            write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab library floors")
            print(f"{path.name}  {len(levels)} mips  {path.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
