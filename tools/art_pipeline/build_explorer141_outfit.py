"""Bake and attach outfit maps while preserving the original explorer rig.

    blender -b --factory-startup --debug-cycles --python-exit-code 1 \
        -P build_explorer141_outfit.py -- EMPTY_OUTPUT

The production path requires the RTX 4090. --cpu-preview writes CPU-labelled
preview files only. --inspect checks the source rig and chart layout without Blender.
"""

from argparse import ArgumentParser
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import struct
import sys

import numpy as np

# Blender's -P runner does not put the script directory on sys.path.
ART_PIPELINE = Path(__file__).resolve().parent
sys.path.insert(0, str(ART_PIPELINE))

from bake_explorer141_outfit import FABRICS, bake_swatches
from bake_parlor140_materials import png
from build_explorer_skin import Sculpt, body, glb, head, limbs


ROOT = ART_PIPELINE.parents[1]
SOURCE = ROOT / "assets/kits/models/explorer-skinned.glb"
SOURCE_SHA256 = "a083f4a1b8d02a87f4be71fe814df3e605bfd630669fc8f06a8fa5d726c3fc2e"
OUTPUT = "explorer-skinned-v141.glb"
COLS, ROWS = 4, 2
# Ordered cloth shells in the original builder. Matching the entire source GLB
# locks these component spans and their vertex colours, not only the count.
CHART_FOR = {
    1: "jacket",
    16: "pack",
    17: "pack-flap",
    35: "sleeve",
    38: "denim",
    41: "boot",
    47: "sleeve",
    50: "denim",
    53: "boot",
}


class Charts(Sculpt):
    def __init__(self):
        super().__init__()
        self.parts = []

    def loaf(self, *args, **options):
        start = len(self.positions)
        super().loaf(*args, **options)
        self.parts.append((start, len(self.positions)))

    def tape(self, *args, **options):
        start = len(self.positions)
        super().tape(*args, **options)
        self.parts.append((start, len(self.positions)))


def split(raw):
    magic, version, size, json_size, marker = struct.unpack_from("<4sIII4s", raw)
    if (magic, version, size, marker) != (b"glTF", 2, len(raw), b"JSON"):
        raise ValueError("Expected an embedded glTF 2.0 model")
    document = json.loads(raw[20:20+json_size])
    bin_size, marker = struct.unpack_from("<I4s", raw, 20+json_size)
    blob = raw[28+json_size:]
    if marker != b"BIN\x00" or bin_size != len(blob):
        raise ValueError("Incomplete glTF binary section")
    return document, blob


def uv_layout(raw, tile):
    s = Charts()
    body(s)
    head(s)
    for sign, first in [(-1, 2), (1, 7)]:
        limbs(s, sign, first)
    if len(s.parts) != 59 or sha256(raw).hexdigest() != SOURCE_SHA256 or glb(s) != raw:
        raise ValueError("The baseline explorer does not match the ordered rig/chart source")

    positions = np.asarray(s.positions)
    texcoords = np.empty((len(positions), 2), dtype="<f4")
    owners = np.empty(len(positions), dtype=np.uint8)
    width, height = COLS * tile, ROWS * tile
    padding = tile // 16
    chart_counts = {name: 0 for name in FABRICS}
    for index, (start, end) in enumerate(s.parts):
        name = CHART_FOR.get(index, "neutral")
        chart_counts[name] += end - start
        number = FABRICS.index(name)
        col, row = number % COLS, number // COLS
        points = positions[start:end]
        x, y, z = points.T
        if name == "boot":
            # Follow the actual toe and heel, with tilt to resolve the closed toe cap.
            q = np.column_stack((x + .158*y, z + .39*y))
        else:
            # A tilted rest-pose chart resolves the closed loft end caps without
            # duplicating skin vertices. Both sides can share cloth response.
            q = np.column_stack((x + .196*z, y + .318*z))
        q = (q - np.min(q, axis=0)) / np.ptp(q, axis=0)
        q[:, 1] = 1. - q[:, 1]
        inside = tile - 2 * padding - 1
        start_px = np.array([col*tile, row*tile]) + padding + .5
        texcoords[start:end] = (start_px + q*inside) / np.array([width, height])
        owners[start:end] = number
    faces = np.asarray(s.faces)
    if not np.all(owners[faces] == owners[faces[:, 0, None]]):
        raise ValueError("A face crosses artwork charts")
    sampled = texcoords[faces].astype(np.float64)
    first, second = sampled[:, 1] - sampled[:, 0], sampled[:, 2] - sampled[:, 0]
    twice_area = np.abs(first[:, 0]*second[:, 1] - first[:, 1]*second[:, 0])
    if not np.isfinite(texcoords).all() or twice_area.min() < 1.e-10:
        raise ValueError("Degenerate float32 UV triangle in the garment atlas")
    return texcoords, dict(
        original_sha256=SOURCE_SHA256,
        vertices=len(s.positions),
        triangles=len(s.faces),
        joints=12,
        mapped_vertices=chart_counts,
        atlas_size=[width, height],
        gutter_px=padding,
        min_double_uv_area=float(twice_area.min()),
        material_index=0,
    )


def pack(swatches, tile):
    pad = tile // 16
    inner = tile - 2 * pad
    gains = np.ones((ROWS*tile, COLS*tile, 2), np.float32)
    means = {}
    for index, name in enumerate(FABRICS):
        image = swatches[name]
        if image.shape != (inner, inner, 2) or not np.isfinite(image).all():
            raise ValueError(f"Invalid data for {name}")
        row, col = (index // COLS)*tile, (index % COLS)*tile
        image = np.clip(image, 0., 1.)
        gains[row:row+tile, col:col+tile] = np.pad(image, ((pad, pad), (pad, pad), (0,0)),
                                                   mode="edge")
        means[name] = [float(v) for v in image.mean(axis=(0,1))]
    color = 1.055 * gains[:, :, 0] ** (1. / 2.4) - .055
    rgb = np.repeat(np.rint(color[:, :, None] * 255.), 3, axis=2).astype(np.uint8)
    normalizer = np.ones_like(color, dtype=np.uint8) * 255
    rough_g = np.rint(gains[:, :, 1]*255.).astype(np.uint8)
    rough = np.stack((normalizer, rough_g, np.zeros_like(normalizer)), axis=2)
    return {"explorer141-color.png": png(rgb, srgb=True),
            "explorer141-rough.png": png(rough, srgb=False)}, means


def append(raw, coords, maps):
    baseline, original_blob = split(raw)
    document = deepcopy(baseline)
    blob = bytearray(original_blob)

    def push(payload, target=None):
        index = len(document["bufferViews"])
        descriptor = {"buffer": 0, "byteOffset": len(blob), "byteLength": len(payload)}
        if target is not None:
            descriptor["target"] = target
        document["bufferViews"].append(descriptor)
        blob.extend(payload)
        blob.extend(bytes((-len(blob)) % 4))
        return index

    uvs = len(document["accessors"])
    document["accessors"].append({
        "bufferView": push(coords.tobytes(), 34962), "componentType": 5126,
        "count": len(coords), "type": "VEC2",
    })
    primitive = document["meshes"][0]["primitives"][0]
    primitive["attributes"]["TEXCOORD_0"] = uvs
    document["samplers"] = [{"magFilter": 9729, "minFilter": 9987,
                             "wrapS": 33071, "wrapT": 33071}]
    document["images"], document["textures"] = [], []
    for i, (name, payload) in enumerate(maps.items()):
        document["images"].append({"name": name, "mimeType": "image/png",
                                   "bufferView": push(payload)})
        document["textures"].append({"sampler": 0, "source": i})
    pbr = document["materials"][0]["pbrMetallicRoughness"]
    pbr["baseColorTexture"] = {"index": 0}
    pbr["metallicRoughnessTexture"] = {"index": 1}
    document["buffers"][0]["byteLength"] = len(blob)

    # Compare exact untouched structures rather than a re-exported mesh.
    retained = deepcopy(document)
    for key in ("samplers", "images", "textures"):
        del retained[key]
    del retained["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"]
    for key in ("baseColorTexture", "metallicRoughnessTexture"):
        del retained["materials"][0]["pbrMetallicRoughness"][key]
    retained["bufferViews"] = retained["bufferViews"][:len(baseline["bufferViews"])]
    retained["accessors"] = retained["accessors"][:len(baseline["accessors"])]
    retained["buffers"] = baseline["buffers"]
    if retained != baseline or not blob.startswith(original_blob):
        raise ValueError("Appended textures changed the original rig payload")

    info = json.dumps(document, separators=(",", ":"), ensure_ascii=True).encode("ascii")
    info += b" " * ((-len(info)) % 4)
    result = (struct.pack("<4sII", b"glTF", 2, 28 + len(info) + len(blob))
              + struct.pack("<I4s", len(info), b"JSON") + info
              + struct.pack("<I4s", len(blob), b"BIN\x00") + blob)
    return result, sha256(original_blob).hexdigest()


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, nargs="?")
    parser.add_argument("--source", type=Path, default=SOURCE)
    parser.add_argument("--backend", choices=("CUDA", "OPTIX"), default="CUDA")
    parser.add_argument("--size", type=int, choices=(128,256), default=256,
                        help="Pixel extent of one chart, including the 1/16 edge gutter")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--inspect", action="store_true")
    mode.add_argument("--cpu-preview", action="store_true")
    arguments = sys.argv[sys.argv.index("--")+1:] if "--" in sys.argv else sys.argv[1:]
    args = parser.parse_args(arguments)
    raw = args.source.read_bytes()
    coords, receipt = uv_layout(raw, args.size)
    if args.inspect:
        print(json.dumps(receipt, indent=2))
        return
    if args.output is None:
        parser.error("A new output directory is required")
    if args.output.exists() and any(args.output.iterdir()):
        raise ValueError(f"Use an empty output directory: {args.output}")

    import bpy

    swatches, bake_report = bake_swatches(bpy, args.size - args.size//8, args.backend,
                                         args.cpu_preview)
    maps, means = pack(swatches, args.size)
    result, original_bin_sha256 = append(raw, coords, maps)
    model_name = OUTPUT.replace(".glb", ".cpu-preview.glb") if args.cpu_preview else OUTPUT
    receipt.update(bake_report)
    receipt.update(
        model=model_name, model_sha256=sha256(result).hexdigest(),
        original_bin_prefix_sha256=original_bin_sha256,
        texcoord0_sha256=sha256(coords.tobytes()).hexdigest(),
        map_means_linear_by_chart=means,
        map_sha256={name: sha256(payload).hexdigest() for name, payload in maps.items()},
        base_color="sRGB multiplier of original linear COLOR_0",
        roughness="linear RGB [1, multiplier of retained .87, 0]",
    )
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output/model_name).write_bytes(result)
    for name, data in maps.items():
        (args.output/name).write_bytes(data)
    (args.output/"explorer141-outfit.json").write_text(json.dumps(receipt, indent=2)+"\n",
                                                      encoding="utf-8")
    print(json.dumps(receipt, indent=2))


if __name__ == "__main__":
    main()
