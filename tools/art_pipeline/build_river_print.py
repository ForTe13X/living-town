"""Build an original river print in a rebated timber frame for a gallery flat."""

import argparse
from pathlib import Path

from build_court_props import ROOT, Model


def river_print(inputs):
    model = Model("river-print", inputs)
    paper = model.material(
        "Heron on the River / pigment on paper",
        (1.0, 1.0, 1.0),
        0.96,
        base="river-heron.jpg",
    )
    mat = model.material("Ivory cut mat", (0.86, 0.78, 0.61), 0.93)
    timber = model.material("Oiled walnut", (0.19, 0.11, 0.058), 0.65)
    edge = model.material("Exposed inner bevel", (0.42, 0.28, 0.15), 0.79)
    model.box(mat, (0.0, 0.39, 0.0), (1.14, 0.78, 0.015))
    for sign in (-1, 1):
        model.box(timber, (sign * 0.551, 0.39, 0.006), (0.038, 0.78, 0.035))
        model.box(timber, (0.0, 0.39 + sign * 0.371, 0.006), (1.064, 0.038, 0.035))
        model.box(edge, (sign * 0.529, 0.39, 0.009), (0.006, 0.704, 0.012))
        model.box(edge, (0.0, 0.39 + sign * 0.349, 0.009), (1.052, 0.006, 0.012))
    model.quad(
        paper,
        [
            (-0.482, 0.069, 0.008),
            (0.482, 0.069, 0.008),
            (0.482, 0.711, 0.008),
            (-0.482, 0.711, 0.008),
        ],
    )
    return model


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--inputs", type=Path, default=Path(__file__).parent / "inputs")
    cli.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = cli.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    river_print(args.inputs).write(args.output)
