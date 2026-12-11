"""Compare named native screenshots as unmasked, decoded RGBA pixels."""

import argparse
from hashlib import sha256
from itertools import combinations
import json
from pathlib import Path

import numpy as np
from PIL import Image


def read_frame(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGBA"))


def compare(runs, manifest, frame_list="captures"):
    if len(runs) < 2:
        raise ValueError("At least two capture directories are required")
    reports = [json.loads((run / manifest).read_text(encoding="utf-8-sig")) for run in runs]
    names = [frame["image"] for frame in reports[0][frame_list]]
    if not names or len(names) != len(set(names)):
        raise ValueError("Capture names must be nonempty and distinct")
    for report in reports[1:]:
        if names != [frame["image"] for frame in report[frame_list]]:
            raise ValueError("Capture manifests name different stills or orders")
    labels = [str(run) for run in runs]
    comparisons = list(combinations(range(len(runs)), 2))
    results = {}
    for name in names:
        frames = [read_frame(run / name) for run in runs]
        shape = frames[0].shape
        if any(frame.shape != shape for frame in frames[1:]):
            raise ValueError(f"Pixel dimensions differ at {name}")
        counts = []
        first_changes = []
        for a, b in comparisons:
            changed = np.any(frames[a] != frames[b], axis=2)
            counts.append(int(np.count_nonzero(changed)))
            if counts[-1]:
                y, x = map(int, np.unravel_index(changed.argmax(), changed.shape))
                first_changes.append({"x": x, "y": y, "a": frames[a][y, x].tolist(),
                                      "b": frames[b][y, x].tolist()})
            else:
                first_changes.append(None)
        results[name] = {
            "width": shape[1], "height": shape[0],
            "rgbaSha256": [sha256(frame.tobytes()).hexdigest() for frame in frames],
            "changedPixels": counts, "firstChangedPixel": first_changes,
        }
    return {"runs": labels, "runIndexPairs": comparisons,
            "identicalManifests": [reports[a] == reports[b] for a, b in comparisons],
            "stills": results}


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("runs", nargs="+", type=Path)
    cli.add_argument("--manifest", default="housing-mix-report.json")
    cli.add_argument("--frame-list", default="captures", help="Manifest field listing the named stills")
    args = cli.parse_args()
    print(json.dumps(compare(args.runs, args.manifest, args.frame_list), indent=2))
