"""Build a floor-centred hooked rug with a woven binding and looped fringe."""

import argparse
from pathlib import Path

from build_court_props import ROOT, Model


def marsh_rug(inputs):
    rug = Model("marsh-rug", inputs)
    wool = rug.material("Marsh cranes / hooked wool", (1, 1, 1), 1, base="marsh-cranes.jpg")
    binding = rug.material("Madder edge binding", (0.32, 0.095, 0.051), 1)
    linen = rug.material("Unbleached linen warp", (0.67, 0.54, 0.35), 1)
    rug.box(binding, (0, 0.008, 0), (2.52, 0.016, 1.68))
    rug.quad(wool, [
        (-1.255, 0.018, 0.835), (1.255, 0.018, 0.835),
        (1.255, 0.018, -0.835), (-1.255, 0.018, -0.835),
    ])
    # Pairs of warp strands join into a small tapered tassel on each short edge.
    for i in range(40):
        z = (i - 19.5) * 0.041
        for side in (-1, 1):
            tip = side * (1.34 + 0.01 * ((i * 7) % 3) / 2)
            points = [
                (side * 1.26, 0.010, z + 0.014),
                (tip, 0.005, z + 0.005),
                (tip, 0.005, z - 0.005),
                (side * 1.26, 0.010, z - 0.014),
            ]
            rug.quad(linen, points if side == 1 else points[::-1])
    return rug


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--inputs", type=Path, default=Path(__file__).parent / "inputs")
    cli.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = cli.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    marsh_rug(args.inputs).write(args.output)
