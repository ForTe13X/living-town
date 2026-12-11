"""Bake a polished, through-body aggregate for bank hall floor tiles."""

from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, noise, write_ktx2
from build_library138_surfaces import mips


ROOT = Path(__file__).resolve().parents[2]
PERIOD = 1.80


def aggregate():
    rng = np.random.default_rng(149093)
    paste = noise(rng, 8) - 0.5
    fines = noise(rng, 171) - 0.5
    colour = np.array([213.0, 207.0, 193.0]) + (8 * paste + 5 * fines)[..., None]
    height = 0.00019 * paste + 0.00009 * fines
    roughness = 0.38 + 0.060 * paste + 0.025 * fines
    minerals = np.array([
        [235., 230., 216.], [184., 179., 166.], [156., 152., 143.],
        [123., 120., 112.], [173., 159., 145.], [203., 197., 179.],
    ])
    for _ in range(5600):
        length = (0.0018 + 0.019 * rng.random() ** 2.6) * SIZE / PERIOD
        area, u, v = local_patch(rng.uniform(0., SIZE, size=2), rng.uniform(0., np.pi),
                                 length, length * rng.uniform(0.48, 0.90))
        across = v + rng.uniform(-0.40, 0.40) * u
        # These clipped faces and internal grains read as ground mineral chips.
        contour = np.maximum.reduce([abs(u + 0.43 * across), abs(across),
                                     abs(0.77 * u - 0.57 * across)])
        coverage = np.clip((1. - contour) * min(2.8, length * 1.6), 0., 1.)
        quartz = minerals[rng.integers(len(minerals))] + rng.uniform(-8., 8.)
        face = quartz + 5. * np.clip(u - 0.61 * across, -1., 1.)[..., None]
        colour[area] += (face - colour[area]) * coverage[..., None]
        height[area] += rng.uniform(-0.00012, 0.00022) * coverage
        roughness[area] += rng.uniform(-0.10, 0.06) * coverage
    return height, colour, roughness


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/surfaces")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    for channel, levels in mips(*aggregate(), PERIOD).items():
        path = output / f"bank149-polished-aggregate-{channel}.ktx2"
        write_ktx2(path, levels, channel == "Diffuse", writer=b"Survival Lab bank aggregate")
        print(f"{path.name}  {len(levels)} mips  {path.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()
