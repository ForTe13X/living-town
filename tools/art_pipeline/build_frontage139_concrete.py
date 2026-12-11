"""Bake original broom-finished yard concrete on a repeating 2.15 m tile."""

from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from build_ground_soils import SIZE, local_patch, noise, write_ktx2
from build_library138_surfaces import mips


ROOT = Path(__file__).resolve().parents[2]
PERIOD = 2.15


def concrete():
    rng = np.random.default_rng(139718)
    axis = (np.arange(SIZE, dtype=np.float32) + .5) / SIZE
    warp = noise(rng, 7) - .5
    stones = noise(rng, 163) - .5
    fog = noise(rng, 11) * .69 + noise(rng, 32) * .31 - .5
    # Brush marks follow the cast run while their fines feather across it.
    ripples = np.sin(2 * np.pi * (171 * axis + 1.70 * warp))
    ripples += .36 * np.sin(2 * np.pi * (102 * axis + .94 * warp))
    scrub = .46 + .47 * np.sin(2 * np.pi * (5 * axis[:, None] + 1.26 * warp)) ** 2
    sweep = ripples * scrub
    height = .00040 * sweep + .00036 * stones + .00022 * fog
    shade = 13 * fog + 6.8 * stones + 2.3 * sweep
    colour = np.array([177., 176., 167.]) + shade[..., None]
    roughness = .825 + .059 * fog + .035 * stones + .026 * sweep

    # Minute chipped pits rather than deep cracks across the working path.
    for _ in range(1250):
        length = rng.uniform(.0024, .0089) * SIZE / PERIOD
        area, u, v = local_patch(rng.uniform(0., SIZE, size=2), rng.uniform(0., np.pi),
                                 length, length * rng.uniform(.44, .81))
        rim = np.clip(1.1 - abs(u)**1.5 - abs(v+.19*u)**2, 0., 1.)
        colour[area] -= rim[..., None] * rng.uniform(4., 18.)
        height[area] -= rng.uniform(.00010, .00052) * rim
        roughness[area] += rim * .033
    return height, colour, roughness


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/surfaces")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    for channel, levels in mips(*concrete(), PERIOD).items():
        write_ktx2(output / f"frontage139-broom-concrete-{channel}.ktx2",
                   levels, channel == "Diffuse", writer=b"Survival Lab frontage concrete")


if __name__ == "__main__":
    main()
