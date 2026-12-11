"""Compare fresh native PNG/float-PCM captures without normalizing differences."""
import argparse
import hashlib
import itertools
import json
from pathlib import Path
import re
import struct

import numpy as np
from PIL import Image


def sha(data):
    return hashlib.sha256(data).hexdigest()


def pcm(path):
    data = path.read_bytes()
    assert data[:4] == b"RIFF" and data[8:12] == b"WAVE"
    at = 12
    fmt = None
    samples = None
    while at + 8 <= len(data):
        kind, length = struct.unpack_from("<4sI", data, at)
        payload = data[at + 8:at + 8 + length]
        if kind == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", payload)
        if kind == b"data":
            samples = payload
        at += 8 + length + length % 2
    assert fmt and samples and fmt[0] == 3 and fmt[5] == 32
    values = np.frombuffer(samples, dtype="<f4")
    return {"path": str(path), "fileSha256": sha(data), "pcmSha256": sha(samples),
            "channels": fmt[1], "sampleRate": fmt[2], "samples": len(values),
            "duration": len(values) / fmt[1] / fmt[2],
            "nonzeroSamples": int(np.count_nonzero(values)),
            "peak": float(np.max(np.abs(values)))}, values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-root", type=Path, required=True)
    parser.add_argument("--frames-root", type=Path, required=True)
    args = parser.parse_args()
    run = args.run_root
    text = (run / "stdout.log").read_text(encoding="utf-8-sig", errors="replace")
    states = [json.loads(match.group(1)) for match in re.finditer(r"REFERENCE_REPEAT state\s+(\{[^\r\n]+\})", text)]
    report = {"kind": "original-vs-original native raw-boundary repeatability",
              "scope": "Same-process controlled paused scenes; not identical whole-world or mixer-state replays",
              "protocol": json.loads((run / "probe-protocol.json").read_text(encoding="utf-8-sig")),
              "sceneResults": [], "exactParityClaim": False}
    for scene in ["stationary", "inventory", "door_zombie"]:
        captures = []
        images = []
        audio = []
        scene_states = [state for state in states if state["scene"] == scene]
        assert len(scene_states) == 3, (scene, len(scene_states))
        for trial in range(1, 4):
            path = args.frames_root / f"{scene}-{trial}.png"
            with Image.open(path) as image:
                rgba = np.asarray(image.convert("RGBA")).copy()
                captures.append({"trial": trial, "png": str(path), "width": image.width,
                                 "height": image.height, "originalMode": image.mode,
                                 "fileSha256": sha(path.read_bytes()), "rgbaSha256": sha(rgba.tobytes())})
                images.append(rgba)
            metadata, samples = pcm(run / f"{scene}-{trial}.wav")
            captures[-1]["audio"] = metadata
            audio.append(samples)
        pairs = []
        for a, b in itertools.combinations(range(3), 2):
            pixel_diff = np.any(images[a] != images[b], axis=2)
            overlap = min(len(audio[a]), len(audio[b]))
            bits_a = audio[a][:overlap].view("<u4")
            bits_b = audio[b][:overlap].view("<u4")
            pairs.append({"trials": [a + 1, b + 1],
                          "rawPixelsEqual": bool(np.array_equal(images[a], images[b])),
                          "differingPixels": int(np.count_nonzero(pixel_diff)),
                          "rawPcmEqual": bool(len(audio[a]) == len(audio[b]) and np.array_equal(bits_a, bits_b)),
                          "overlapSamplesCompared": overlap,
                          "differingOverlapSampleBits": int(np.count_nonzero(bits_a != bits_b)),
                          "sampleCountDifference": len(audio[b]) - len(audio[a])})
        varied = [key for key in scene_states[0] if key not in ("trial", "wallClockMillis")
                  and len({json.dumps(state[key]) for state in scene_states}) > 1]
        report["sceneResults"].append({"scene": scene, "captures": captures, "pairs": pairs,
                                      "observedStates": scene_states, "variedObservedStateFields": varied,
                                      "rawFrameRepeatable": all(pair["rawPixelsEqual"] for pair in pairs),
                                      "rawPcmRepeatable": all(pair["rawPcmEqual"] for pair in pairs)})
    report["unresolvedInputs"] = [
        "FPS-derived multiplier varies even while simulation world time is paused.",
        "Render/UI animation phase and injected performance overlay are not reset or masked.",
        "FMOD ambience, event/mixer phase, native callback timing and exact recording sample boundaries are not reset.",
        "Selected scalar observations do not freeze complete object, animation, random, renderer or audio state.",
        "Door/zombie state is verified by native object observations; camera and line of sight can occlude them."]
    output = run / "raw-repeatability-report.json"
    output.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps({"report": str(output), "scenes": [{"scene": scene["scene"],
        "frameEqualPairs": sum(pair["rawPixelsEqual"] for pair in scene["pairs"]),
        "pcmEqualPairs": sum(pair["rawPcmEqual"] for pair in scene["pairs"]),
        "pixelDifferences": [pair["differingPixels"] for pair in scene["pairs"]],
        "variedState": scene["variedObservedStateFields"]} for scene in report["sceneResults"]]}))


if __name__ == "__main__":
    main()
