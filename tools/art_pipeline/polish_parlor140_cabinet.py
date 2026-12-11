"""Bind the baked walnut maps without re-exporting the parlor cabinet mesh."""

import argparse
import json
import struct
from hashlib import sha256
from pathlib import Path


MODELS = Path(__file__).resolve().parents[2] / "assets" / "kits" / "models"
WALNUT = "Quarter cut walnut"
MAPS = {
    "base": "walnut-base.png",
    "normal": "walnut-normal.png",
    "roughness": "walnut-rough.png",
}


def read_glb(path):
    raw = path.read_bytes()
    if struct.unpack_from("<4sII", raw) != (b"glTF", 2, len(raw)):
        raise ValueError(f"Expected a complete GLB 2.0 file: {path}")
    json_size, json_type = struct.unpack_from("<I4s", raw, 12)
    end = 20 + json_size
    bin_size, bin_type = struct.unpack_from("<I4s", raw, end)
    if json_type != b"JSON" or bin_type != b"BIN\x00" or end + 8 + bin_size != len(raw):
        raise ValueError(f"Expected one JSON and one binary chunk: {path}")
    return json.loads(raw[20:end]), raw[end + 8:]


def append_png(document, binary, path, sampler):
    content = path.read_bytes()
    if len(content) < 33 or content[:8] != b"\x89PNG\r\n\x1a\n" or content[12:16] != b"IHDR":
        raise ValueError(f"Expected a PNG texture: {path}")
    width, height = struct.unpack_from(">II", content, 16)
    binary.extend(b"\x00" * (-len(binary) % 4))
    view = len(document["bufferViews"])
    document["bufferViews"].append(
        {"buffer": 0, "byteOffset": len(binary), "byteLength": len(content)}
    )
    binary.extend(content)
    image = len(document["images"])
    document["images"].append(
        {"name": path.stem, "bufferView": view, "mimeType": "image/png"}
    )
    texture = len(document["textures"])
    document["textures"].append({"source": image, "sampler": sampler})
    return {"index": texture}, {
        "file": path.name,
        "width": width,
        "height": height,
        "sha256": sha256(content).hexdigest(),
    }


def encode_glb(document, binary):
    document["buffers"][0]["byteLength"] = len(binary)
    payload = json.dumps(document, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    payload += b" " * (-len(payload) % 4)
    binary.extend(b"\x00" * (-len(binary) % 4))
    return (
        struct.pack("<4sII", b"glTF", 2, 28 + len(payload) + len(binary))
        + struct.pack("<I4s", len(payload), b"JSON")
        + payload
        + struct.pack("<I4s", len(binary), b"BIN\x00")
        + binary
    )


def polish(baseline, maps, output):
    document, original = read_glb(baseline)
    [material_index] = [
        index for index, material in enumerate(document["materials"])
        if material.get("name") == WALNUT
    ]
    primitives = [
        primitive for mesh in document["meshes"] for primitive in mesh["primitives"]
        if primitive.get("material") == material_index
    ]
    if not primitives or any(
        not {"NORMAL", "TEXCOORD_0"} <= primitive["attributes"].keys()
        for primitive in primitives
    ):
        raise ValueError("The walnut needs its original normals and UVs.")
    material = document["materials"][material_index]
    pbr = material["pbrMetallicRoughness"]
    sampler = document["textures"][pbr["baseColorTexture"]["index"]]["sampler"]
    binary = bytearray(original)
    receipts = {}
    textures = {}
    for role, name in MAPS.items():
        textures[role], receipts[role] = append_png(document, binary, maps / name, sampler)
    pbr["baseColorTexture"] = textures["base"]
    pbr["metallicRoughnessTexture"] = textures["roughness"]
    material["normalTexture"] = {**textures["normal"], "scale": 0.24}

    encoded = encode_glb(document, binary)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(encoded)
    return {
        "source": baseline.name,
        "asset": output.name,
        "source_sha256": sha256(baseline.read_bytes()).hexdigest(),
        "asset_sha256": sha256(encoded).hexdigest(),
        "original_payload_sha256": sha256(original).hexdigest(),
        "preserved_payload_bytes": len(original),
        "material": WALNUT,
        "maps": receipts,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--maps", type=Path, required=True)
    parser.add_argument("--baseline", type=Path, default=MODELS / "parlor-side-cabinet.glb")
    parser.add_argument("--output", type=Path, default=MODELS / "parlor140-side-cabinet.glb")
    parser.add_argument("--receipt", type=Path)
    args = parser.parse_args()
    if args.baseline.resolve() == args.output.resolve():
        parser.error("Choose a separate output for the new cabinet edition.")
    result = json.dumps(polish(args.baseline, args.maps, args.output), indent=2)
    if args.receipt:
        args.receipt.write_text(result + "\n", encoding="utf-8")
    print(result)


if __name__ == "__main__":
    main()
