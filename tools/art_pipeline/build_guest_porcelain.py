"""Bake original guest-bath porcelain on the CPU with MaterialCraft 0.4.1.

    python tools/art_pipeline/build_guest_porcelain.py --materialcraft PATH --verify-repeat --preview

Pillow is required. CLI, graphs, bitmap sources, and receipts stay in the local
authoring workspace. The two exported GLBs are independent of the tool at runtime.
"""

import argparse
import hashlib
import json
import math
import os
from dataclasses import dataclass
from pathlib import Path
import sys

from PIL import Image

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded

from build_court_props import Model, ROOT
from guest_floor import GUEST_FLOOR_QUAD

SIZE = 512
TILE_PX = SIZE // 4
CHANNELS = ("basecolor", "height", "roughness", "ambientocclusion")
SCALAR_MODES = dict.fromkeys(("ambientocclusion", "roughness", "metallic", "height"), "L")
MODES = {"basecolor": "RGBA", "normal": "RGBA", **SCALAR_MODES}


@dataclass(frozen=True)
class Palette:
    body: tuple[float, float, float]
    grout: tuple[float, float, float]
    insert: tuple[float, float, float]
    insert_radius: float
    glaze_roughness: float
    seed: int


PALETTES = {
    "sage": Palette((0.73, 0.748, 0.658), (0.47, 0.475, 0.406), (0.371, 0.456, 0.346), 12.0, 0.33, 17711),
    "sand": Palette((0.776, 0.715, 0.602), (0.540, 0.479, 0.384), (0.477, 0.371, 0.285), 9.0, 0.41, 17729),
}


def smooth(low, high, value):
    t = max(0.0, min(1.0, (value - low) / (high - low)))
    return t * t * (3 - 2 * t)


def unorm8(value):
    return round(255 * max(0.0, min(1.0, value)))


def joint_distance(pixel, pitch):
    offset = (pixel + 0.5) % pitch
    return min(offset, pitch - offset)


def input_bitmaps(folder, palette):
    base, height, roughness, occlusion = [], [], [], []
    tile_tints = ((-1, 2, 0, 1), (2, 0, 3, 1), (0, -2, 1, 3), (1, 2, 0, -1))
    x_to_grout = [joint_distance(x, TILE_PX) for x in range(SIZE)]
    x_to_insert = [joint_distance(x, 2 * TILE_PX) for x in range(SIZE)]
    for y in range(SIZE):
        v = (y + 0.5) / SIZE
        for x in range(SIZE):
            u = (x + 0.5) / SIZE
            bevel = smooth(1.4, 5.5, min(x_to_grout[x], x_to_grout[y]))
            # Integer spatial frequencies wrap. The wider joint repeats every two tiles.
            glaze = (
                0.52 * math.sin(math.tau * (9 * u + 4 * v))
                + 0.30 * math.cos(math.tau * (15 * u - 11 * v))
                + 0.18 * math.sin(math.tau * (22 * u + 29 * v))
            )
            lozenge = x_to_insert[x] + x_to_insert[y]
            radius = palette.insert_radius
            insert = 1 - smooth(radius, radius + 3, lozenge)
            insert_face = 1 - smooth(radius - 2, radius + 2, lozenge)
            tile_face = bevel * (1 - insert)
            raised = tile_face + insert_face
            tint = (tile_tints[y // TILE_PX][x // TILE_PX] + 1.45 * glaze) / 255
            rgb = []
            for clay, mortar, accent in zip(palette.body, palette.grout, palette.insert):
                grout = mortar + 0.015 * glaze
                color = grout + (clay + tint - grout) * tile_face
                color += (accent + 0.008 * glaze - grout) * insert_face
                rgb.append(unorm8(color))
            base.append(tuple(rgb))
            height.append(unorm8(0.36 + 0.32 * raised + 0.005 * glaze))
            roughness.append(unorm8(0.70 - (0.70 - palette.glaze_roughness) * raised + 0.026 * glaze))
            occlusion.append(unorm8(0.73 + 0.245 * raised + 0.010 * glaze))
    for name, pixels in zip(CHANNELS, (base, height, roughness, occlusion)):
        image = Image.new("RGB" if name == "basecolor" else "L", (SIZE, SIZE))
        image.putdata(pixels)
        image.save(folder / f"source-{name}.png")


def run(cli, folder, *args):
    process = run_bounded(
        [str(cli), *args],
        timeout_s=90,
        cwd=folder,
        text=True,
        encoding="utf-8",
        capture_output=True,
        env={**os.environ, "MATERIALCRAFT_NO_PREFS": "1"},
    )
    if process.returncode:
        raise RuntimeError(f"MaterialCraft {args[0]} failed: {process.stdout}\n{process.stderr}")
    return process.stdout.strip()


def author(cli, folder, kind, palette):
    scaffold = "template.sbs"
    asset = f"guest-floor-porcelain-{kind}.sbs"
    run(cli, folder, "new", "pbr", scaffold, "--name", kind, "--size", str(SIZE))
    nodes = json.loads(run(cli, folder, "info", scaffold))["graph"]["nodes"]
    outputs = {n["params"]["identifier"]["v"]: n["id"] for n in nodes if n["def"] == "output"}
    if outputs.keys() != MODES.keys():
        raise ValueError(f"Unexpected PBR template outputs: {sorted(outputs)}")
    first = max(node["id"] for node in nodes) + 1
    steps = []

    def command(operation, **params):
        steps.append({"id": operation, "params": params})

    command("graph.seed", seed=palette.seed)
    command("graph.context", physicalSize=[1.0, 1.0, 0.003], tiling=[True, True])
    for i, name in enumerate(CHANNELS):
        node = first + i
        resource = f"porcelain-{name}"
        command("file.importBitmap", path=f"source-{name}.png", name=resource)
        command("graph.resource.add", resource=resource, at=[-280, 180 * i])
        if name != "basecolor":
            command("graph.node.param", id=node, param="colour_space", value=1)
            command("graph.node.param", id=node, param="color_mode", value={"t": "bool", "v": False})
        command("graph.connect", **{"from": node, "to": outputs[name]})
    normal = first + len(CHANNELS)
    command("graph.node.add", **{
        "def": "normal", "at": [0, 180],
        "params": {"intensity": 0.35, "opengl": {"t": "bool", "v": True}},
    })
    command("graph.connect", **{"from": first + CHANNELS.index("height"), "to": normal})
    command("graph.connect", **{"from": normal, "to": outputs["normal"]})
    batch = {"open": scaffold, "steps": steps, "save": asset}
    (folder / "author.json").write_text(json.dumps(batch, indent=2) + "\n", encoding="utf-8")
    result = json.loads(run(cli, folder, "batch", "author.json"))
    if result["failed"] or result["completed"] != len(steps):
        raise ValueError(f"Material authoring batch did not complete: {result.get('failed')}")
    graph = json.loads(run(cli, folder, "info", asset))["graph"]
    if any(node["cooked"]["error"] for node in graph["nodes"]):
        raise ValueError(f"MaterialCraft reported a cook error for {asset}")
    return asset


def bake(cli, folder, asset, destination):
    report = json.loads(run(cli, folder, "export", asset, destination, "--format", "png", "--depth", "8", "--size", str(SIZE)))
    maps = {}
    for filename in report["files"]:
        path = folder / filename
        channel = path.stem.rsplit("_", 1)[-1]
        with Image.open(path) as image:
            if image.size != (SIZE, SIZE) or image.mode != MODES[channel]:
                raise ValueError(f"Unexpected {channel} export shape or mode: {image.size} {image.mode}")
        maps[channel] = path
    if maps.keys() != MODES.keys():
        raise ValueError(f"MaterialCraft exporter omitted a channel: {sorted(maps)}")
    return maps


def write_model(folder, out, kind, maps):
    orm = "orm-linear.png"
    with (
        Image.open(maps["ambientocclusion"]) as occlusion,
        Image.open(maps["roughness"]) as roughness,
        Image.open(maps["metallic"]) as metal,
    ):
        if metal.getextrema() != (0, 0):
            raise ValueError("A glazed ceramic bake unexpectedly contains metal")
        Image.merge("RGB", (occlusion, roughness, metal)).save(folder / orm)

    model = Model(f"guest-floor-porcelain-{kind}", folder)
    material = model.material(
        f"{kind.title()} glazed porcelain", (1, 1, 1), 1.0, 1.0,
        base=maps["basecolor"].relative_to(folder).as_posix(),
        normal=maps["normal"].relative_to(folder).as_posix(), arm=orm,
    )
    model.quad(material, GUEST_FLOOR_QUAD)

    def repeat(scene):
        scene["samplers"][0].update(wrapS=10497, wrapT=10497)

    model.write(out, configure_scene=repeat)
    return out / f"{model.name}.glb"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--materialcraft", type=Path, required=True, help="MaterialCraft CLI executable")
    parser.add_argument("--work", type=Path, default=ROOT / "local/art/guest-porcelain")
    parser.add_argument("--out", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--verify-repeat", action="store_true", help="Repeat the CPU cook in a fresh process and compare the PNG bytes")
    parser.add_argument("--preview", action="store_true", help="Render each 3-by-3 material plane on the CPU")
    options = parser.parse_args()
    cli = options.materialcraft.resolve(strict=True)
    options.work.mkdir(parents=True, exist_ok=True)
    options.out.mkdir(parents=True, exist_ok=True)
    report = {"materialcraft": run(cli, options.work, "--version"), "resolution": SIZE, "tile_width_metres": 0.25, "palettes": {}}
    for kind, palette in PALETTES.items():
        folder = (options.work / kind).resolve()
        folder.mkdir(exist_ok=True)
        input_bitmaps(folder, palette)
        graph = author(cli, folder, kind, palette)
        maps = bake(cli, folder, graph, "maps")
        hashes = {key: digest(path) for key, path in maps.items()}
        if options.verify_repeat:
            repeated = bake(cli, folder, graph, "maps-repeat")
            if any(maps[key].read_bytes() != repeated[key].read_bytes() for key in maps):
                raise ValueError(f"MaterialCraft CPU export for {kind} changed on repeat")
        glb = write_model(folder, options.out, kind, maps)
        if options.preview:
            run(cli, folder, "render", graph, "repeat-plane.png", "--size", "720x540", "--scene", "plane",
                "--yaw", "28", "--pitch", "43", "--tiling", "3", "--full", "--hq", "--displacement", "0")
        report["palettes"][kind] = {"graph_seed": palette.seed, "repeated": options.verify_repeat,
                                    "map_sha256": hashes, "glb_sha256": digest(glb)}
    (options.work / "receipt.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
