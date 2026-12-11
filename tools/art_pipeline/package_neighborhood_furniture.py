"""Pack Poly Haven's metre-scale 1K glTFs into standalone game GLBs.

Supply a cache with <asset>/<asset>.gltf and its original relative dependencies.
Equivalent downloads are listed by https://api.polyhaven.com/files/<asset>, gltf/1k/gltf.
"""

import argparse
import json
import math
import struct
from pathlib import Path

# World +Z is behind a seated actor. Account for the sources' local mesh axes.
ASSETS = {
    "dining_chair_02": ("walnut-dining-chair", 180),
    "painted_wooden_chair_02": ("painted-spindle-chair", 90),
    "ClassicNightstand_01": ("carved-nightstand", 0),
    "side_table_01": ("oak-side-table", 0),
    "modern_arm_chair_01": ("living-armchair", 180),
}


def chunk(data, tag, pad):
    data += pad * (-len(data) % 4)
    return struct.pack("<I4s", len(data), tag) + data


def pack(source, slug, angle, dest):
    root = source / slug
    doc = json.loads((root / (slug + ".gltf")).read_bytes())
    (node,) = doc["nodes"]
    (mesh,) = doc["meshes"]
    bounds = [doc["accessors"][p["attributes"]["POSITION"]] for p in mesh["primitives"]]
    low = [min(a["min"][i] for a in bounds) for i in range(3)]
    high = [max(a["max"][i] for a in bounds) for i in range(3)]
    if "scale" in node or "translation" in node or "matrix" in node:
        raise ValueError("Unexpected source transform")
    yaw = math.radians(angle)
    x, _, z = [(a + b) / 2 for a, b in zip(low, high, strict=True)]
    node["rotation"] = [0, math.sin(yaw / 2), 0, math.cos(yaw / 2)]
    node["translation"] = [
        -x * math.cos(yaw) - z * math.sin(yaw),
        -low[1],
        x * math.sin(yaw) - z * math.cos(yaw),
    ]
    (buffer,) = doc["buffers"]
    binary = bytearray((root / buffer.pop("uri")).read_bytes())
    for img in doc["images"]:
        data = (root / img.pop("uri")).read_bytes()
        binary.extend(b"\0" * (-len(binary) % 4))
        img["bufferView"] = len(doc["bufferViews"])
        doc["bufferViews"].append(
            {"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)}
        )
        binary.extend(data)
    buffer["byteLength"] = len(binary)
    doc["asset"]["copyright"] = f"Poly Haven {slug}, CC0"
    payload = chunk(
        json.dumps(doc, separators=(",", ":")).encode(), b"JSON", b" "
    ) + chunk(bytes(binary), b"BIN\0", b"\0")
    dest.write_bytes(struct.pack("<4sII", b"glTF", 2, 12 + len(payload)) + payload)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    for slug, (name, yaw) in ASSETS.items():
        pack(args.source, slug, yaw, args.output / (name + ".glb"))
