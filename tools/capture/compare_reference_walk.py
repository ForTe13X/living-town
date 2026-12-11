"""Compare two completed native lodging visits at unmodified image and FMOD boundaries."""

import argparse
import json
from collections import defaultdict
from pathlib import Path

import numpy as np
from analyze_repeatability import pcm
from compare_native_stills import read_frame


def visit(run, stills):
    events = defaultdict(list)
    for line in (
        (run / "stdout.log").read_text(encoding="utf8", errors="replace").splitlines()
    ):
        if "> HOTEL29 " in line:
            event, *args = line.split("> HOTEL29 ", 1)[1].split("\t")
            events[event].append(args)
    if len(events["COMPLETE"]) != 1 or events["FAIL"]:
        raise ValueError(f"Expected a completed visit in {run}")
    shots = [name for name, _tick in events["SHOT"]]
    if not shots or len(set(shots)) != len(shots):
        raise ValueError("Missing or duplicated screenshot events")
    return {
        "timeline": [row[1:] for row in events["POS"]],
        "stages": [(row[0], row[1], *row[3:]) for row in events["HIT"]],
        "ticks": int(events["COMPLETE"][0][1]),
        "images": {name: stills / (name + ".png") for name in shots},
        "wave": run / "native-mixer.wav",
    }


def compare(a, b):
    if list(a["images"]) != list(b["images"]):
        raise ValueError("Requested views or their order differ")
    images = []
    for name in a["images"]:
        first, second = (read_frame(v["images"][name]) for v in (a, b))
        if first.shape != second.shape:
            raise ValueError(f"Framebuffer dimensions differ at {name}")
        changed = np.any(first != second, axis=2)
        y, x = np.nonzero(changed)
        images.append(
            {
                "view": name,
                "size": list(first.shape[:2][::-1]),
                "pixels": changed.size,
                "differing_pixels": int(x.size),
                "first_different_xy": [int(x[0]), int(y[0])] if x.size else None,
            }
        )
    (meta_a, pcm_a), (meta_b, pcm_b) = (pcm(v["wave"]) for v in (a, b))
    if (meta_a["channels"], meta_a["sampleRate"]) != (
        meta_b["channels"],
        meta_b["sampleRate"],
    ):
        raise ValueError("FMOD channel counts or rates differ")
    overlap = min(len(pcm_a), len(pcm_b))
    unequal = pcm_a[:overlap].view("<u4") != pcm_b[:overlap].view("<u4")
    diffs = int(np.count_nonzero(unequal))
    return {
        "ticks": [a["ticks"], b["ticks"]],
        "position_counts": [len(v["timeline"]) for v in (a, b)],
        "identical_positions_and_room_labels": a["timeline"] == b["timeline"],
        "identical_ordered_waypoints": a["stages"] == b["stages"],
        "images": images,
        "overlapping_color_pixels": sum(r["pixels"] for r in images),
        "differing_color_pixels": sum(r["differing_pixels"] for r in images),
        "audio": {
            "recordings": [meta_a, meta_b],
            "overlapping_float_channel_samples": overlap,
            "differing_sample_bits_count": diffs,
            "first_different_sample_index": int(unequal.argmax()) if diffs else None,
        },
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for key in ("run_a", "stills_a", "run_b", "stills_b", "output"):
        cli.add_argument(key, type=Path)
    args = cli.parse_args()
    result = compare(visit(args.run_a, args.stills_a), visit(args.run_b, args.stills_b))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf8")
