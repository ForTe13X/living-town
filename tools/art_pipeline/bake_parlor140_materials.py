"""Bake only the owned parlor cabinet's existing walnut material.

Use Blender in background mode with a new output directory.

    blender -b --factory-startup --debug-cycles --python-exit-code 1 \
        -P bake_parlor140_materials.py -- OUT

The RTX 4090 is required. The job bakes color and a packed height/roughness
field on a temporary UV plane, then computes periodic OpenGL tangent normals.
The source GLB is read-only. The material factors remain the exporter's concern.
Use "python bake_parlor140_materials.py --inspect" to check the source without Blender.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import tau
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import time
import zlib

import numpy as np


ROOT = Path(__file__).resolve().parents[2]
DEFAULT_MODEL = ROOT / "assets/kits/models/parlor-side-cabinet.glb"
MATERIAL = "Quarter cut walnut"
# Original embedded JPEG means, independently measured in linear and sRGB.
WALNUT_LINEAR = (.250689, .093484, .038558)
WALNUT_SRGB = (137.02, 86.02, 55.02)
PERIOD_METRES = (.62, .32)
HEIGHT_METRES = .00068


def source_material(path):
    raw = path.read_bytes()
    magic, version, size, json_size, marker = struct.unpack_from("<4sIII4s", raw)
    if (magic, version, size, marker) != (b"glTF", 2, len(raw), b"JSON"):
        raise ValueError(f"{path} must be an embedded glTF 2.0 asset")
    document = json.loads(raw[20:20 + json_size])
    blob_size, marker = struct.unpack_from("<I4s", raw, 20 + json_size)
    blob = raw[28 + json_size:]
    if marker != b"BIN\x00" or blob_size != len(blob):
        raise ValueError("Missing or incomplete GLB binary chunk")

    def view(index):
        entry = document["bufferViews"][index]
        start = entry.get("byteOffset", 0)
        return blob[start:start + entry["byteLength"]]

    choices = [i for i, material in enumerate(document["materials"])
               if material["name"] == MATERIAL]
    if len(choices) != 1:
        raise ValueError(f"Expected one {MATERIAL!r} material on the cabinet")
    index = choices[0]
    pbr = document["materials"][index]["pbrMetallicRoughness"]
    if pbr["baseColorFactor"] != [.90, .86, .81, 1.] or pbr["roughnessFactor"] != .48:
        raise ValueError("Cabinet material palette changed")
    if pbr.get("metallicFactor", 1.) != 0.:
        raise ValueError("The walnut panel must remain dielectric")
    texture_info = pbr["baseColorTexture"]
    uv_set = texture_info.get("texCoord", 0)
    if uv_set != 0 or texture_info.get("extensions"):
        raise ValueError("Expected untransformed TEXCOORD_0")
    uv_views = []
    uv_points = 0
    for mesh in document["meshes"]:
        for primitive in mesh["primitives"]:
            if primitive.get("material") != index:
                continue
            attrs = primitive["attributes"]
            if not {"POSITION", "NORMAL", "TEXCOORD_0"} <= attrs.keys():
                raise ValueError("Walnut needs existing normals and UVs")
            accessor = document["accessors"][attrs["TEXCOORD_0"]]
            if accessor["componentType"] != 5126 or accessor["type"] != "VEC2":
                raise ValueError("Expected floating-point TEXCOORD_0 pairs")
            data = view(accessor["bufferView"])
            expected_stride = 8
            if document["bufferViews"][accessor["bufferView"]].get("byteStride", 8) != expected_stride:
                raise ValueError("Expected packed float32 UV tiles")
            start = accessor.get("byteOffset", 0)
            count = accessor["count"]
            uv = np.frombuffer(data, dtype="<f4", count=count * 2, offset=start).reshape(-1, 2)
            unit_corners = np.array([[0., 1.], [1., 1.], [1., 0.], [0., 0.]])
            if count % 4 or not np.all(uv.reshape(-1, 4, 2) == unit_corners):
                raise ValueError("The authored walnut faces no longer share unit UV tiles")
            uv_views.append(data[start:start + count * expected_stride])
            uv_points += count
    if uv_points == 0:
        raise ValueError("No cabinet walnut geometry found")
    texture = document["textures"][texture_info["index"]]
    image = document["images"][texture["source"]]
    if image.get("mimeType") != "image/jpeg":
        raise ValueError("Expected the owned walnut JPEG in the source cabinet")
    baseline = view(image["bufferView"])
    receipt = {
        "source": str(path.resolve()),
        "source_sha256": sha256(raw).hexdigest(),
        "material": MATERIAL,
        "material_index": index,
        "base_factor_retained": pbr["baseColorFactor"],
        "roughness_factor_retained": .48,
        "original_base_sha256": sha256(baseline).hexdigest(),
        "texcoord0_sha256": sha256(b"".join(uv_views)).hexdigest(),
        "texcoord0_points": uv_points,
        "lighting_baked_into_color": False,
    }
    return baseline, receipt


def select_device(bpy, backend):
    preferences = bpy.context.preferences.addons["cycles"].preferences
    preferences.compute_device_type = backend
    discovered = preferences.get_devices_for_type(backend)
    matching = [device for device in discovered if device.type == backend and
                device.name in ("NVIDIA GeForce RTX 4090", "GeForce RTX 4090")]
    if len(matching) != 1:
        devices = ", ".join(f"{device.type}: {device.name}" for device in discovered)
        raise RuntimeError(f"Expected one RTX 4090 on {backend}, found {len(matching)} ({devices})")
    device = matching[0]
    for entry in preferences.devices:
        entry.use = entry.id == device.id and entry.type == backend
    return {"backend": backend, "device": device.name, "device_id": device.id,
            "blender": bpy.app.version_string, "scene_device": "GPU"}


class Tile:
    """A material-only sampling surface. The source mesh is never imported."""

    def __init__(self, bpy, baseline):
        mesh = bpy.data.meshes.new("Walnut UV tile")
        mesh.from_pydata([(0., 0., 0.), (1., 0., 0.), (1., 1., 0.), (0., 1., 0.)],
                         [], [(0, 1, 2, 3)])
        mesh.update()
        uv_layer = mesh.uv_layers.new(name="UVMap")
        for loop in mesh.loops:
            vertex = mesh.vertices[loop.vertex_index].co
            uv_layer.data[loop.index].uv = vertex.xy
        obj = bpy.data.objects.new("Walnut bake tile", mesh)
        bpy.context.scene.collection.objects.link(obj)
        obj.select_set(True)
        bpy.context.view_layer.objects.active = obj
        material = bpy.data.materials.new("Periodic cabinet walnut")
        obj.data.materials.append(material)
        material.use_nodes = True
        self.tree = material.node_tree
        self.tree.nodes.clear()
        self.output = self.tree.nodes.new("ShaderNodeOutputMaterial")
        self.emission = self.tree.nodes.new("ShaderNodeEmission")
        self.tree.links.new(self.emission.outputs["Emission"], self.output.inputs["Surface"])
        self.target = self.tree.nodes.new("ShaderNodeTexImage")

        uv = self.tree.nodes.new("ShaderNodeTexCoord").outputs["UV"]
        axes = self.tree.nodes.new("ShaderNodeSeparateXYZ")
        self.tree.links.new(uv, axes.inputs[0])
        self.u, self.v = axes.outputs[:2]
        self.torus = tuple(self.math(function, self.math("MULTIPLY", axis, tau))
                           for axis in (self.u, self.v) for function in ("COSINE", "SINE"))
        growth = self.noise(2.9, 8.5, 2.0)
        pores = self.noise(4.8, 31.0, 1.0)
        phase = self.math("MULTIPLY_ADD", self.v, 21., self.math("MULTIPLY", growth, 1.9))
        ring = self.math("SINE", self.math("MULTIPLY", phase, tau))
        fibres = self.math("MULTIPLY_ADD", ring, .30, .50)
        fibres = self.math("ADD", fibres, self.math("MULTIPLY_ADD", pores, .24, -.12))
        self.fields = self.combine(fibres, self.math("MULTIPLY_ADD", fibres, .20, .82), 0.)

        baseline_node = self.tree.nodes.new("ShaderNodeTexImage")
        baseline_node.image = baseline
        baseline_node.interpolation = "Linear"
        baseline_node.extension = "REPEAT"
        self.tree.links.new(uv, baseline_node.inputs["Vector"])
        blend = self.tree.nodes.new("ShaderNodeMixRGB")
        blend.inputs[1].default_value = (*WALNUT_LINEAR, 1.)
        self.tree.links.new(baseline_node.outputs["Color"], blend.inputs[2])
        mask = self.math("MULTIPLY", self.edge_mask(self.u), self.edge_mask(self.v))
        self.tree.links.new(mask, blend.inputs[0])
        gain = self.math("MULTIPLY_ADD", fibres, .60, .69)
        red = self.math("MULTIPLY_ADD", growth, .12, .94)
        tint = self.tree.nodes.new("ShaderNodeMixRGB")
        tint.blend_type = "MULTIPLY"
        tint.inputs[0].default_value = 1.
        self.tree.links.new(blend.outputs[0], tint.inputs[1])
        self.tree.links.new(self.combine(self.math("MULTIPLY", gain, red), gain, gain),
                            tint.inputs[2])
        self.base = tint.outputs[0]

    def inputs(self, node, *values):
        for socket, value in zip(node.inputs, values):
            if isinstance(value, (float, int)):
                socket.default_value = value
            else:
                self.tree.links.new(value, socket)

    def math(self, op, *args):
        node = self.tree.nodes.new("ShaderNodeMath")
        node.operation = op
        self.inputs(node, *args)
        return node.outputs[0]

    def combine(self, r, g, b):
        node = self.tree.nodes.new("ShaderNodeCombineColor")
        self.inputs(node, r, g, b)
        return node.outputs[0]

    def noise(self, ux, vz, detail):
        a, b, c, d = self.torus
        vector = self.tree.nodes.new("ShaderNodeCombineXYZ")
        self.inputs(vector, self.math("MULTIPLY", a, ux),
                    self.math("MULTIPLY", b, ux), self.math("MULTIPLY", c, vz))
        node = self.tree.nodes.new("ShaderNodeTexNoise")
        node.noise_dimensions = "4D"
        node.inputs["Scale"].default_value = 1.
        node.inputs["Detail"].default_value = detail
        self.tree.links.new(vector.outputs[0], node.inputs["Vector"])
        self.tree.links.new(self.math("MULTIPLY", d, vz), node.inputs["W"])
        return node.outputs["Fac"]

    def edge_mask(self, axis):
        distance = self.math("MINIMUM", axis, self.math("SUBTRACT", 1., axis))
        node = self.tree.nodes.new("ShaderNodeMapRange")
        node.interpolation_type = "SMOOTHSTEP"
        self.inputs(node, distance, 0., .072, 0., 1.)
        return node.outputs[0]

    def bake(self, bpy, label, socket, width, height):
        image = bpy.data.images.new(label, width, height, alpha=True, float_buffer=True,
                                    is_data=True)
        image.colorspace_settings.name = "Non-Color"
        self.target.image = image
        self.target.select = True
        self.tree.nodes.active = self.target
        self.tree.links.new(socket, self.emission.inputs["Color"])
        start = time.perf_counter()
        status = bpy.ops.object.bake(type="EMIT")
        if status != {"FINISHED"}:
            raise RuntimeError(f"{label} bake failed: {status}")
        flat = np.empty(width * height * 4, np.float32)
        image.pixels.foreach_get(flat)
        self.target.image = None
        bpy.data.images.remove(image)
        # Blender's pixel buffer starts at lower-left. PNG and glTF UVs are top-down.
        rgba = flat.reshape(height, width, 4)[::-1]
        if not np.isfinite(rgba).all() or np.min(rgba[:, :, 3]) < .99:
            raise RuntimeError(f"{label} bake did not cover the whole tile")
        elapsed = time.perf_counter() - start
        print(f"{label}: {width}x{height}, {elapsed:.2f}s", flush=True)
        return rgba[:, :, :3], elapsed


def tangent_normal(height):
    height = height * HEIGHT_METRES
    size_y, size_x = height.shape
    dx = (np.roll(height, 1, axis=1) - np.roll(height, -1, axis=1)) * size_x / (2 * PERIOD_METRES[0])
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * size_y / (2 * PERIOD_METRES[1])
    n = np.stack((dx, dy, np.ones_like(height)), axis=2)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    return .5 + .5 * n


def make_maps(color, fields):
    if fields[:, :, 0].std() < .07:
        raise ValueError("Baked wood height lacks usable grain")
    rough = fields[:, :, 1]
    if rough.min() < .79 or rough.max() > 1.01 or rough.std() < .01:
        raise ValueError("Unexpected roughness multiplier")
    srgb = np.where(color <= .0031308, color * 12.92,
                    1.055 * np.maximum(color, 0.) ** (1. / 2.4) - .055)
    if np.max(np.abs(srgb.mean(axis=(0, 1)) * 255 - WALNUT_SRGB)) > 10.:
        raise ValueError("Baked walnut has drifted from the measured source palette")
    encoded = {
        "walnut-base.png": srgb,
        "walnut-normal.png": tangent_normal(fields[:, :, 0]),
        "walnut-rough.png": np.stack((np.ones_like(rough), rough, np.zeros_like(rough)), axis=2),
    }
    return {name: np.rint(np.clip(values, 0, 1) * 255).astype(np.uint8)
            for name, values in encoded.items()}


def png(rgb, srgb):
    # Explicit PNG encoding keeps normal/roughness bytes clear of any view transform.
    height, width, _ = rgb.shape

    def chunk(tag, value):
        return (struct.pack(">I", len(value)) + tag + value
                + struct.pack(">I", zlib.crc32(tag + value)))

    header = chunk(b"IHDR", struct.pack(">2I5B", width, height, 8, 2, 0, 0, 0))
    profile = chunk(b"sRGB", b"\x00") if srgb else b""
    body = chunk(b"IDAT", zlib.compress(b"".join(b"\x00" + row.tobytes() for row in rgb), 9))
    return b"\x89PNG\r\n\x1a\n" + header + profile + body + chunk(b"IEND", b"")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, nargs="?")
    parser.add_argument("--model", type=Path, default=DEFAULT_MODEL)
    parser.add_argument("--inspect", action="store_true", help="Read the source without running Blender")
    parser.add_argument("--backend", choices=("CUDA", "OPTIX"), default="CUDA")
    parser.add_argument("--size", type=int, choices=(128, 256, 512), default=512,
                        help="Width of the 2:1 texture set")
    arguments = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else sys.argv[1:]
    args = parser.parse_args(arguments)
    baseline_bytes, receipt = source_material(args.model)
    if args.inspect:
        print(json.dumps(receipt, indent=2))
        return
    if not args.output:
        parser.error("An output directory is required to bake the material")
    if args.output.exists() and any(args.output.iterdir()):
        raise ValueError(f"Use an empty output directory: {args.output}")

    import bpy

    if not bpy.app.background:
        raise RuntimeError("Use a fresh background Blender process")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    receipt.update(select_device(bpy, args.backend))
    scene.render.engine = "CYCLES"
    scene.cycles.device = "GPU"
    scene.cycles.use_denoising = False
    scene.cycles.samples = 1
    scene.cycles.seed = 140
    scene.render.bake.use_clear = True
    scene.render.bake.use_selected_to_active = False
    scene.render.bake.margin = 0
    print(f"Cycles {receipt['backend']} on {receipt['device']} ({receipt['device_id']})",
          flush=True)
    width, height = args.size, args.size // 2
    with TemporaryDirectory(prefix="walnut140-") as work:
        temp = Path(work) / "original-walnut.jpg"
        temp.write_bytes(baseline_bytes)
        baseline = bpy.data.images.load(str(temp), check_existing=False)
        baseline.colorspace_settings.name = "sRGB"
        tile = Tile(bpy, baseline)
        base, base_time = tile.bake(bpy, "Unlit walnut color", tile.base, width, height)
        fields, fields_time = tile.bake(bpy, "Walnut relief and roughness", tile.fields, width, height)

    maps = make_maps(base, fields)
    receipt["dimensions"] = [width, height]
    receipt["bake_seconds"] = [base_time, fields_time]
    receipt["normal_convention"] = "OpenGL, wrapped gradient, UV extent .62 x .32 m"
    receipt["roughness_encoding"] = "Linear RGB, R=255, G=relative roughness, B=0"
    receipt["maps"] = []
    args.output.mkdir(parents=True, exist_ok=True)
    for name, values in maps.items():
        data = png(values, srgb=name == "walnut-base.png")
        (args.output / name).write_bytes(data)
        receipt["maps"].append({"file": name, "sha256": sha256(data).hexdigest(),
                                "mean_rgb": values.mean(axis=(0, 1)).tolist()})
    (args.output / "walnut-bake.json").write_text(json.dumps(receipt, indent=2) + "\n",
                                                encoding="utf-8")


if __name__ == "__main__":
    main()
