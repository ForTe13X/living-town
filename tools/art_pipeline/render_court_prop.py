"""Render an isolated GLB as an alpha PNG in a fresh background Blender process.

blender -b -noaudio -P render_court_prop.py -- MODEL.glb OUTPUT.png [--yaw 31]
"""

import argparse
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

cli = argparse.ArgumentParser(description=__doc__)
cli.add_argument("model", type=Path)
cli.add_argument("output", type=Path)
cli.add_argument("--yaw", type=float, default=31)
args = cli.parse_args(sys.argv[sys.argv.index("--") + 1 :])
if not bpy.app.background:
    raise RuntimeError("Run in a fresh background Blender process")
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(args.model.resolve()))
scene = bpy.context.scene
bounds = [
    obj.matrix_world @ Vector(corner)
    for obj in scene.objects
    if obj.type == "MESH"
    for corner in obj.bound_box
]
lo = Vector(tuple(min(p[i] for p in bounds) for i in range(3)))
hi = Vector(tuple(max(p[i] for p in bounds) for i in range(3)))
center = (lo + hi) / 2
size = max(hi - lo)


def aim(obj):
    obj.rotation_euler = (center - obj.location).to_track_quat("-Z", "Y").to_euler()


angle = math.radians(args.yaw)
bpy.ops.object.camera_add(
    location=center
    + size * Vector((2.4 * math.sin(angle), -2.4 * math.cos(angle), 1.13))
)
camera = bpy.context.object
aim(camera)
camera.data.type = "ORTHO"
camera.data.ortho_scale = size * 1.45
scene.camera = camera
for location, energy, spread in [
    ((-2, -3, 4), 260, 3.1),
    ((2, -1, 2), 125, 2.1),
    ((1, 2, 3), 225, 2.0),
]:
    bpy.ops.object.light_add(type="AREA", location=center + Vector(location) * size)
    light = bpy.context.object
    light.data.energy = energy * size * size
    light.data.shape = "DISK"
    light.data.size = spread * size
    aim(light)
scene.world = bpy.data.worlds.new("Overcast daylight")
scene.world.use_nodes = True
scene.world.node_tree.nodes["Background"].inputs["Color"].default_value = (
    0.70,
    0.75,
    0.80,
    1,
)
scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.35
scene.render.engine = "CYCLES"
scene.cycles.samples = 20
scene.cycles.seed = 34
scene.cycles.use_denoising = True
scene.render.film_transparent = True
scene.render.resolution_x = scene.render.resolution_y = 768
scene.render.resolution_percentage = 100
scene.render.image_settings.color_mode = "RGBA"
scene.render.filepath = str(args.output.resolve())
args.output.parent.mkdir(parents=True, exist_ok=True)
bpy.ops.render.render(write_still=True)
