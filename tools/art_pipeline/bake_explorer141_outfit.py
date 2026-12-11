"""Cycles shader fields for the explorer's fitted clothing charts."""

from math import tau

import numpy as np

from bake_parlor140_materials import Tile, select_device


FABRICS = ("jacket", "sleeve", "denim", "pack", "pack-flap", "boot", "neutral")


class FabricTile(Tile):
    def __init__(self, bpy):
        mesh = bpy.data.meshes.new("Outfit UV chart")
        mesh.from_pydata([(0., 0., 0.), (1., 0., 0.), (1., 1., 0.), (0., 1., 0.)],
                         [], [(0, 1, 2, 3)])
        mesh.update()
        uv_layer = mesh.uv_layers.new(name="UVMap")
        for loop in mesh.loops:
            uv_layer.data[loop.index].uv = mesh.vertices[loop.vertex_index].co.xy
        obj = bpy.data.objects.new("Outfit chart bake tile", mesh)
        bpy.context.scene.collection.objects.link(obj)
        obj.select_set(True)
        bpy.context.view_layer.objects.active = obj
        material = bpy.data.materials.new("Field surveyor cloth")
        obj.data.materials.append(material)
        material.use_nodes = True
        self.tree = material.node_tree
        self.tree.nodes.clear()
        self.emission = self.tree.nodes.new("ShaderNodeEmission")
        output = self.tree.nodes.new("ShaderNodeOutputMaterial")
        self.tree.links.new(self.emission.outputs["Emission"], output.inputs["Surface"])
        self.target = self.tree.nodes.new("ShaderNodeTexImage")
        axes = self.tree.nodes.new("ShaderNodeSeparateXYZ")
        uv = self.tree.nodes.new("ShaderNodeTexCoord").outputs["UV"]
        self.tree.links.new(uv, axes.inputs[0])
        self.u, self.v = axes.outputs[:2]
        self.torus = tuple(self.math(function, self.math("MULTIPLY", axis, tau))
                           for axis in (self.u, self.v) for function in ("COSINE", "SINE"))
        self.dye = self.noise(1.7, 2.2, 2.0)
        self.yarn = self.noise(19., 27., 1.0)

    def ramp(self, axis, start, end, low, high):
        node = self.tree.nodes.new("ShaderNodeMapRange")
        node.interpolation_type = "SMOOTHSTEP"
        self.inputs(node, axis, start, end, low, high)
        return node.outputs[0]

    def band(self, axis, center, reach):
        distance = self.math("ABSOLUTE", self.math("SUBTRACT", axis, center))
        return self.ramp(distance, 0., reach, 1., 0.)

    def sum(self, bias, *terms):
        for field, magnitude in terms:
            bias = self.math("MULTIPLY_ADD", field, magnitude, bias)
        return bias

    def thread(self, axis, frequency):
        return self.math("ABSOLUTE", self.math("SINE", self.math("MULTIPLY", axis, tau * frequency)))

    def cloth(self, warp, weft):
        return self.math("MULTIPLY", self.thread(self.u, warp), self.thread(self.v, weft))

    def seam(self):
        return self.math("MAXIMUM", self.band(self.u, .07, .064),
                         self.band(self.u, .93, .064))

    def fields(self, kind):
        if kind == "jacket":
            weave = self.cloth(43., 29.)
            hem = self.ramp(self.v, .015, .145, 1., 0.)
            elbow = self.band(self.v, .61, .29)
            ripstop = self.cloth(7., 11.)
            gain = self.sum(.952, (self.dye, .043), (weave, .014), (ripstop, -.020),
                            (self.seam(), -.056), (hem, -.102), (elbow, .009))
            rough = self.sum(.942, (weave, .054), (hem, -.106), (self.seam(), -.043))
        elif kind == "sleeve":
            weave = self.cloth(21., 38.)
            cuff = self.ramp(self.v, .035, .145, 1., 0.)
            fold = self.band(self.v, .435, .135)
            gain = self.sum(.955, (self.dye, .041), (weave, .025), (fold, .017),
                            (cuff, -.094), (self.seam(), -.038))
            rough = self.sum(.940, (weave, .042), (fold, .017), (cuff, -.126))
        elif kind == "denim":
            twill_axis = self.sum(0., (self.u, .57), (self.v, 1.))
            twill = self.thread(twill_axis, 39.)
            knee = self.band(self.v, .405, .166)
            cuff = self.ramp(self.v, .02, .13, 1., 0.)
            gain = self.sum(.918, (self.dye, .07), (twill, .022), (knee, .058),
                            (cuff, -.067), (self.seam(), -.036))
            rough = self.sum(.947, (twill, .031), (knee, .020), (cuff, -.055))
        elif kind == "pack":
            duck = self.cloth(34., 46.)
            hem = self.ramp(self.v, .06, .27, 1., 0.)
            gain = self.sum(.944, (self.dye, .060), (duck, .026), (hem, -.080),
                            (self.seam(), -.044))
            rough = self.sum(.936, (duck, .052), (hem, -.043))
        elif kind == "pack-flap":
            duck = self.cloth(38., 19.)
            binding = self.ramp(self.v, .045, .18, 1., 0.)
            gain = self.sum(.952, (self.dye, .041), (duck, .025), (binding, -.088),
                            (self.seam(), -.040))
            rough = self.sum(.926, (duck, .061), (binding, -.074))
        elif kind == "boot":
            toe = self.ramp(self.v, .48, .91, 0., 1.)
            polish = self.math("MULTIPLY", toe, self.band(self.u, .53, .57))
            gain = self.sum(.917, (self.dye, .064), (self.yarn, .028),
                            (polish, .052), (self.seam(), -.045))
            rough = self.sum(.899, (self.yarn, .075), (polish, -.205))
        else:
            raise ValueError(f"Unknown fabric {kind}")
        return self.combine(gain, rough, 0.)


def bake_swatches(bpy, size, backend, preview):
    if not bpy.app.background:
        raise RuntimeError("Use a fresh background Blender process")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    if preview:
        device = {"backend": "CPU preview", "blender": bpy.app.version_string}
        scene.cycles.device = "CPU"
        scene.render.threads_mode = "FIXED"
        scene.render.threads = 2
    else:
        device = select_device(bpy, backend)
        scene.cycles.device = "GPU"
        print(f"Cycles {backend} on {device['device']} ({device['device_id']})", flush=True)
    scene.cycles.samples = 1
    scene.cycles.seed = 141
    scene.cycles.use_denoising = False
    scene.render.bake.use_clear = True
    scene.render.bake.use_selected_to_active = False
    scene.render.bake.margin = 0
    tile = FabricTile(bpy)
    maps = {}
    seconds = {}
    for fabric in FABRICS[:-1]:
        data, seconds[fabric] = tile.bake(bpy, f"{fabric} color and roughness",
                                         tile.fields(fabric), size, size)
        if data[:, :, 0].std() < .011 or data[:, :, 1].std() < .008:
            raise ValueError(f"{fabric} has insufficient baked variation")
        if np.min(data[:, :, :2]) < .64 or np.max(data[:, :, :2]) > 1.12:
            raise ValueError(f"{fabric} has out-of-range material response")
        maps[fabric] = data[:, :, :2]
    maps["neutral"] = np.ones((size, size, 2), dtype=np.float32)
    return maps, {"device": device, "per_chart_seconds": seconds}
