"""Compare preselected floor patches and fixed-clock control frames in the clinical capture."""

import argparse
import json
from pathlib import Path
from statistics import median

from PIL import Image, ImageChops, ImageStat

# Pixel centers measured from the upper left of each original-resolution PNG.
# Source and Bevy use different rooms, camera projections and screen sizes.
PATCHES = {
    "source": {
        "occupied": [(853, 606), (975, 640), (1124, 638)],
        "unseen_adjacent_ward": [(1152, 784), (1280, 784)],
    },
    "ward-1": {
        "occupied": [(808, 454), (928, 504), (1068, 550)],
        "closed_nursing": [(1411, 773)],
        "closed_bath": [(1405, 48)],
    },
    "source_holdout": {"occupied": [(994, 621), (1080, 655), (1199, 660)]},
    "ward-2": {"occupied": [(656, 432), (550, 412), (457, 433)]},
    "closed-ward": {"concealed_ward_projection": [(389, 461), (453, 562)]},
}
CONTROLS = ("closed-ward", "examination", "bank", "cinema")


def linear(code):
    value = code / 255
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


def relative_y(rgb):
    return sum(w * linear(c) for w, c in zip((0.2126, 0.7152, 0.0722), rgb))


def measure(path, scenario):
    with Image.open(path) as input_image:
        image = input_image.convert("RGB")
    size = (1920, 1010) if scenario.startswith("source") else (1440, 900)
    if image.size != size:
        raise ValueError(f"{path}: expected {size}, got {image.size}")
    result = {}
    for label, centers in PATCHES[scenario].items():
        patches = []
        for x, y in centers:
            roi = image.crop((x - 6, y - 6, x + 7, y + 7))
            values = list(roi.getdata())
            rgb = [int(median(channel)) for channel in zip(*values)]
            ys = [relative_y(sample) for sample in values]
            patches.append(
                {
                    "center": [x, y],
                    "median_rgb": rgb,
                    "median_relative_y": round(median(ys), 4),
                    "channel_stddev": [round(v, 2) for v in ImageStat.Stat(roi).stddev],
                }
            )
        result[label] = {
            "patches": patches,
            "median_relative_y": round(
                median([p["median_relative_y"] for p in patches]), 4
            ),
            "median_rgb": [median(c) for c in zip(*(p["median_rgb"] for p in patches))],
        }
    return result


def read_json(root, name):
    return json.loads((root / name).read_text(encoding="utf-8"))


def compare(before, after, scenario):
    baseline = before / scenario
    actual = after / scenario
    old_clock = read_json(baseline, "movie-clock.json")
    new_clock = read_json(actual, "movie-clock.json")
    old_frames = read_json(baseline, "movie-clock.rgba-blake3.json")["frames"]
    new_frames = read_json(actual, "movie-clock.rgba-blake3.json")["frames"]
    old_state = read_json(baseline, "world-observation.json")
    new_state = read_json(actual, "world-observation.json")
    if not (
        old_state["save_round_trip"]
        and new_state["save_round_trip"]
        and old_clock["fixedClock"]
        and new_clock["fixedClock"]
    ):
        raise ValueError(f"{scenario}: missing save or fixed-clock verification")
    with (
        Image.open(baseline / "02-later.png") as a,
        Image.open(actual / "02-later.png") as b,
    ):
        delta = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
        rgb_peaks = [band[1] for band in delta.getextrema()]
    return {
        "same_clock": old_clock == new_clock,
        "same_observation": old_state == new_state,
        "rgba_frames_before": len(old_frames),
        "rgba_frames_after": len(new_frames),
        "matching_rgba_frames": sum(a == b for a, b in zip(old_frames, new_frames)),
        "later_max_channel_delta": rgb_peaks,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument(
        "--source-holdout",
        type=Path,
        help="Second installed upper ward at (13571,1713,4)",
    )
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path, required=True)
    args = parser.parse_args()
    result = {
        "method": "13x13 pixels per patch, no rescaling. Median 8-bit sRGB and relative Y from decoded sRGB, D65 weights. Each patch has equal weight in the summary.",
        "source": measure(args.source, "source"),
    }
    if args.source_holdout:
        result["source_holdout"] = measure(args.source_holdout, "source_holdout")
    for arm in ("before", "after"):
        root = getattr(args, arm)
        result[arm] = {
            scenario: measure(root / scenario / "02-later.png", scenario)
            for scenario in PATCHES
            if not scenario.startswith("source")
        }
    result["replays"] = {
        s: compare(args.before, args.after, s) for s in ("ward-1", "ward-2", *CONTROLS)
    }
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
