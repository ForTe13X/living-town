"""Check native GPU provenance and export a timecoded guide beside a regional film."""

import argparse
import itertools
import json
import sys
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def stamp(seconds):
    seconds = int(seconds)
    return f"{seconds // 60}:{seconds % 60:02}"


def describe(event):
    a = event["action"]
    d = event["details"]
    if a == "greeting":
        return f"{d['a']} greets {d['b']}."
    if a == "bank deposit":
        return f"Placed {d['item'].replace('_', ' ')} in the safe-deposit drawer."
    if a == "watch projection":
        return f"Watched the moving screen for {int(d['seconds'])} seconds."
    if a == "harvest":
        return f"Picked {d['item']}. The plot has {d['remaining']} units left. Its {d['waybill']['quantity']}-unit shipment is in transit."
    if a == "machine":
        name = {"HeadSaw": "head saw", "FillingLine": "filling line"}.get(
            d["kind"], d["kind"].lower()
        )
        return f"Approached the {name} controls."
    if a == "ascend":
        return f"Took the stair to floor {d['level'] + 1}."
    return None


def write_guide(root):
    receipt = read(root / "walkthrough-verification.json")
    film = root / "a-walk-through-the-region.mp4"
    embedded = json.loads(
        run_bounded(
            ["ffprobe", "-v", "error", "-show_chapters", "-of", "json", film],
            timeout_s=60,
            capture_output=True,
            check=True,
        ).stdout
    )["chapters"]
    fps = receipt["fps"]
    lines = [
        "# A walk through the region",
        "",
        "Full native takes, joined in chapter order at normal gameplay speed. Each chapter starts at its own regional address. Enable the English subtitle track for observed actions.",
        "",
        f"The recording contains {receipt['frames']:,} native frames at {fps} fps and {receipt['native_pcm_samples']:,} samples of lossless game audio. The default audio track is AAC. The second track preserves the native PCM.",
        "",
        "| Time | Chapter | Seed | Native evidence |",
        "| --- | --- | ---: | --- |",
    ]
    moments = []
    total_gpu = 0
    for native, chapter, track in zip(
        receipt["sources"], receipt["chapters"], embedded, strict=True
    ):
        first = chapter["start_frame"]
        assert track["tags"]["title"] == chapter["title"]
        assert abs(float(track["start_time"]) - first / fps) <= 0.001
        directory = Path(chapter["source"]).parent
        proof = read(next(directory.glob("*.rgba-blake3.json")))
        expected = list(range(native["frames"]))
        assert proof["gpuReadbackSlots"] == expected
        assert len(proof["frames"]) == len(expected)
        total_gpu += len(expected)
        gameplay = native["gameplay"]
        message = f"{native['native_cues']} audio cues"
        if gameplay:
            message += f", {gameplay['steps']} movement steps"
        else:
            message += ", authored player-input tour"
        lines.append(
            f"| {stamp(first / fps)} | {chapter['title']} | {native['seed']} | {message} |"
        )
        seen = set()
        for event in gameplay.get("actions", []):
            label = describe(event)
            if label and label not in seen:
                seen.add(label)
                moments.append(f"- {stamp(first / fps + event['time'])} — {label}")
        trace = directory / "walkthrough.json"
        if trace.exists():
            people = read(trace).get("people", [])
            for a, b in itertools.pairwise(people):
                for recipe, count in b["production"].items():
                    if recipe not in seen and count > a["production"].get(recipe, 0):
                        seen.add(recipe)
                        moments.append(
                            f"- {stamp(first / fps + b['time'])} — First recorded completion of the {recipe} operation in this chapter."
                        )
    assert total_gpu == receipt["frames"] == receipt["exact_decoded_source_frames"]

    def moment_time(line):
        minutes, seconds = line.split(" ")[1].split(":")
        return int(minutes) * 60 + int(seconds)

    lines += [
        "",
        "## Recorded actions",
        "",
        *sorted(moments, key=moment_time),
        "",
        f"The native renderer wrote a GPU readback for every one of the {total_gpu:,} output frame slots. Decoded frame and lossless audio comparisons are recorded in [the verification receipt](walkthrough-verification.json).",
        "",
    ]
    field = root / "raw/orchard/walkthrough.json"
    plant = root / "raw/food/start.json"
    if field.is_file() and plant.is_file():
        harvest = next(
            e["details"] for e in read(field)["events"] if e["action"] == "harvest"
        )
        load = harvest["waybill"]
        assert load in read(plant)["stock"]["produce_received"]
        lines += [
            "## Orchard to cannery",
            "",
            f"The farm scene and the food factory scene resume two saved moments from the same supply chain. The orchard had {load['plot']['capacity']} apples. The farm shipped {load['quantity']} on tick {load['departed']}. The player picked one more on camera, leaving {harvest['remaining']}. The factory received the same shipment on tick {load['due']}. Both saves contain the matching field, shed, receiving rack and quantity.",
            "",
        ]
    if fix := receipt.get("save_fix"):
        chapters = ", ".join(fix["chapters"])
        lines += [
            "## Capture revisions",
            "",
            f"The {chapters} chapter used client {fix['revision'][:7]}. {fix['reason']} The other chapters used {fix['original_revision']}. Both executable hashes are recorded in [the save-fix receipt](save-fix.json).",
            "",
        ]
    (root / "chapter-guide.md").write_text("\n".join(lines), encoding="utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    write_guide(parser.parse_args().root)
