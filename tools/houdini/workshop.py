"""Cook changed town fittings with Python or hython. See README.md for scene editing."""

import argparse
import hashlib
from functools import lru_cache
import sys
from pathlib import Path

IN_HOUDINI = (
    Path(sys.executable).stem.lower().startswith("hython") or "hou" in sys.modules
)
if IN_HOUDINI:
    import hou

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import batch
from fittings import catalogue
from gauges import TRIANGLE, VERTEX, ValidationSession, validate
from joinery import FINISHES, unit

# Short, fixed, cosine-weighted rays use only the current asset as the
# occluder. Rotating a house cannot move baked shadows between shelves.
CONTACT = """
vector n = normalize(v@N);
vector axis = abs(n.y) < 0.95 ? set(0,1,0) : set(1,0,0);
vector t = normalize(cross(n,axis));
vector b = cross(t,n);
vector origin = @P + n * 0.002;
float occlusion = 0;
int count = 32;
for (int i = 0; i < count; i++) {
    float phi = 2.39996323 * i;
    float z = (i+0.5) / count;
    vector d = sqrt(z)*(cos(phi)*t+sin(phi)*b) + sqrt(1-z)*n;
    vector hit, uv;
    if (intersect(0, origin, d*0.44, hit, uv) >= 0) {
        occlusion += 1.0 - smooth(0.02,0.44,distance(origin,hit));
    }
}
f@exposure = 1.0 - 0.6 * occlusion/count;
"""


def stock(parts):
    geo = hou.Geometry()
    geo.addAttrib(hou.attribType.Prim, "finish", "")
    geo.addAttrib(hou.attribType.Prim, "name", "")
    geo.addAttrib(hou.attribType.Prim, "Cd", (1.0, 1.0, 1.0))
    for part in parts:
        rgb = tuple((v / 255) ** 2.2 for v in bytes.fromhex(FINISHES[part.finish]))
        points = geo.createPoints(
            [tuple(v * 0.001 for v in xyz) for xyz in part.points]
        )
        for face in part.faces:
            poly = geo.createPolygon()
            # Houdini polygons are clockwise when viewed from outside.
            for i in reversed(face):
                poly.addVertex(points[i])
            poly.setAttribValue("finish", part.finish)
            poly.setAttribValue("name", part.label.replace(" ", "_"))
            poly.setAttribValue("Cd", rgb)
    return geo


def add_stash(node, name, geo):
    stash = node.createNode("stash", name)
    stash.parm("stash").set(geo)
    stash.setColor(hou.Color((0.69, 0.49, 0.20)))
    return stash


def machining(root, parts, prefix, name):
    merge = root.createNode("merge", prefix + "assembled")
    for r in sorted({p.edge for p in parts}):
        blanks = stock([p for p in parts if p.edge == r])
        cut = add_stash(root, f"{prefix}stock_{r:02d}mm", blanks)
        if r:
            cut = cut.createOutputNode("polybevel::3.0", f"{prefix}ease_{r:02d}mm")
            cut.setParms({"offset": r * 0.001, "divisions": 2 if r >= 12 else 1})
        merge.setNextInput(cut)
    tr = merge.createOutputNode("divide", prefix + "triangle_list")
    tr.setParms({"convex": 1, "usemaxsides": 1, "numsides": 3})
    normal = tr.createOutputNode("normal", prefix + "split_hard_edges")
    normal.parm("cuspangle").set(49.0)
    ambient = normal.createOutputNode("attribwrangle", prefix + "bake_contact")
    ambient.setParms({"class": "vertex", "snippet": CONTACT})
    output = ambient.createOutputNode("null", name)
    output.setColor(hou.Color((0.21, 0.58, 0.38)))
    return output


def sliding_panel(root, part, shell):
    (x, y), rise, extension, panel = part.slide
    moving = machining(root, panel.parts, "slide_", "OUT_PANEL")
    marker = hou.Geometry()
    marker.addAttrib(hou.attribType.Point, "rise_mm", 0)
    marker.addAttrib(hou.attribType.Point, "extension_mm", 0)
    p = marker.createPoint()
    p.setPosition((x * 0.001, y * 0.001, 0.5))
    p.setAttribValue("rise_mm", rise)
    p.setAttribValue("extension_mm", extension)
    project_grips(
        add_stash(root, "slide_handle", marker), moving, "find_handle", "OUT_SLIDE"
    )
    preview = moving.createOutputNode("xform", "preview_slide")
    for channel, attribute in [("ty", "rise_mm"), ("tz", "extension_mm")]:
        preview.parm(channel).setExpression(
            f'point("../OUT_SLIDE",0,"{attribute}",0)*0.0005*(1-cos(180*$T))'
        )
    combined = root.createNode("merge", "PANEL_PREVIEW")
    combined.setNextInput(shell)
    combined.setNextInput(preview)
    return combined


def project_grips(marks, surface, task, output):
    touch = marks.createOutputNode("attribwrangle", task)
    touch.setInput(1, surface)
    touch.setParms(
        {
            "class": "point",
            "snippet": """
vector p, uvw;
int prim = intersect(1, @P, {0,0,-1}, p, uvw);
i@hit = prim >= 0;
if (i@hit) @P = p;
""",
        }
    )
    touch.createOutputNode("null", output)


def assemble(root, part):
    if part.chair:
        first, x, y, stroke = part.chair
        if first:
            table = machining(root, part.parts[:first], "", "OUT_FITTING")
            seat = machining(root, part.parts[first:], "chair_", "OUT_CHAIR")
        else:
            seat = machining(root, part.parts, "", "OUT_FITTING")
        marks = hou.Geometry()
        for lateral in (-x, x):
            marks.createPoint().setPosition(
                (lateral * 0.001, y * 0.001, part.depth * 0.001)
            )
        project_grips(
            add_stash(root, "backrest_marks", marks), seat, "find_backrest", "OUT_REST"
        )
        pull = seat.createOutputNode("xform", "preview_pull")
        pull.parm("tz").setExpression(f"{stroke}*0.0005*(1-cos(180*$T))")
        layout = root.createNode("merge", "CHAIR_PREVIEW")
        if first:
            layout.setNextInput(table)
        layout.setNextInput(pull)
        return layout
    shell = machining(root, part.parts[: part.wall], "", "OUT_FITTING")
    if part.wall is not None:
        wall = machining(root, part.parts[part.wall :], "wall_", "OUT_WALL")
        combined = root.createNode("merge", "WALL_PREVIEW")
        combined.setNextInput(shell)
        combined.setNextInput(wall)
        return combined
    if part.slide:
        return sliding_panel(root, part, shell)
    if part.drive is None:
        return shell
    pivot, axis, rpm, rotor = part.drive
    drive = hou.Geometry()
    drive.addAttrib(hou.attribType.Point, "axis", 0)
    drive.addAttrib(hou.attribType.Point, "rpm", 0)
    point = drive.createPoint()
    point.setPosition(tuple(v * 0.001 for v in pivot))
    point.setAttribValue("axis", axis)
    point.setAttribValue("rpm", rpm)
    add_stash(root, "motor", drive).createOutputNode("null", "OUT_DRIVE")
    moving = machining(root, rotor.parts, "rotor_", "OUT_SPINDLE")
    # The preview is deliberately downstream of every export node.
    # Scrubbing the scene never bakes a different pose into the game.
    preview = moving.createOutputNode("xform", "preview_drive")
    for i, c in enumerate("xyz"):
        preview.parm("p" + c).setExpression(f'point("../OUT_DRIVE",0,"P",{i})')
        preview.parm("r" + c).setExpression(
            f'if(point("../OUT_DRIVE",0,"axis",0)=={i}, $T*6*point("../OUT_DRIVE",0,"rpm",0),0)'
        )
    combined = root.createNode("merge", "MACHINE_PREVIEW")
    combined.setNextInput(shell)
    combined.setNextInput(preview)
    return combined


def measure_entry(contact, shell, depth):
    """Probe the full boot lane from the standing mark to the open side."""
    measure = contact.createOutputNode("attribwrangle", "measure_step")
    measure.setInput(1, shell)
    measure.setParms(
        {
            "class": "point",
            "snippet": """
int outer = 0, inner = 0;
int high = int(rint(@P.y * 1000));
int flat = high;
int tread = 0, extent = 0;
vector hit, uvw;
for (int z = int(rint(@P.z * 1000)); z <= DEPTH; z += 3) {
    int bearing = 0;
    for (int x = -234; x <= 234; x += 26) {
        vector start = set(@P.x + 0.001*x, 0.68, 0.001*z);
        if (intersect(1, start, {0, -0.70, 0}, hit, uvw) < 0) continue;
        int top = int(rint(hit.y * 1000));
        high = max(high, top);
        if (top >= flat - 1) bearing++;
        extent = z;
        if (top > flat + 12) {
            if (!outer) inner = z;
            outer = z;
        }
    }
    if (bearing == 19) tread = z;
}
// Without a raised lip the heel still has to clear the rounded
// edge from the end of usable tread to the last porcelain.
if (!outer) {
    inner = tread;
    outer = extent;
}
v@sill_mm = set(inner, outer, high);
""".replace("DEPTH", str(depth // 2)),
        }
    )
    measure.createOutputNode("null", "OUT_ENTRY")


def measure_diffusers(root, drawing):
    """Bind a light to the cooked shade, including its bevel and rotation."""
    if not drawing.diffusers:
        return
    marks = hou.Geometry()
    marks.addAttrib(hou.attribType.Point, "solid", "")
    marks.addAttrib(hou.attribType.Point, "mode", "")
    for label, mode in drawing.diffusers:
        p = marks.createPoint()
        p.setAttribValue("solid", label)
        p.setAttribValue("mode", mode)
    survey = add_stash(root, "light_sources", marks).createOutputNode(
        "attribwrangle", "measure_shades"
    )
    surface = "OUT_WALL" if drawing.wall is not None else "OUT_FITTING"
    survey.setInput(1, root.node(surface))
    survey.setParms(
        {
            "class": "point",
            "snippet": """
int faces[] = findattribval(1, "prim", "name", s@solid);
i@hit = len(faces) > 0;
vector lo = set(10,10,10), hi = -lo;
foreach (int face; faces) {
    foreach (int p; primpoints(1,face)) {
        vector pos = point(1,"P",p);
        lo = min(lo,pos);
        hi = max(hi,pos);
    }
}
@P = (lo + hi)*0.5;
v@lower = lo;
v@upper = hi;
""",
        }
    )
    survey.createOutputNode("null", "OUT_LIGHTS")


def build(drawings, reused):
    active = (part for part in drawings if part.name not in reused)
    for i, part in enumerate(active):
        root = hou.node("/obj").createNode(
            "geo", "fit_" + part.name, run_init_scripts=False
        )
        root.setParms({"tx": (i % 4) * 2.2, "tz": (i // 4) * 2.6})
        root.setPosition(hou.Vector2((i % 4) * 3, -(i // 4) * 2))
        output = assemble(root, part)
        measure_diffusers(root, part)
        output.setDisplayFlag(True)
        output.setRenderFlag(True)

        # Socket positions can be edited independently of the solids.
        meta = hou.Geometry()
        meta.addAttrib(hou.attribType.Point, "clear_mm", (0, 0, 0))
        for y, w, z, d, h in part.trays:
            point = meta.createPoint()
            point.setPosition((0, y * 0.001, z * 0.001))
            point.setAttribValue("clear_mm", (w, d, h))
        anchors = add_stash(root, "supports", meta)
        anchors.createOutputNode("null", "OUT_SHELVES")
        attachment = hou.Geometry()
        attachment.addAttrib(hou.attribType.Point, "purpose", "")
        attachment.addAttrib(hou.attribType.Point, "quarter_turns", 0)
        if part.contact:
            purpose, x, y, z, turns = part.contact
            point = attachment.createPoint()
            point.setPosition((0.001 * x, 0.001 * y, 0.001 * z))
            point.setAttribValue("purpose", purpose)
            point.setAttribValue("quarter_turns", turns)
        body = add_stash(root, "body_contact", attachment).createOutputNode(
            "null", "OUT_CONTACT"
        )
        if part.contact and part.contact[0] == "stand":
            measure_entry(body, root.node("OUT_FITTING"), part.depth)
        if part.pads:
            probes = hou.Geometry()
            probes.addAttrib(hou.attribType.Point, "purpose", "")
            probes.addAttrib(hou.attribType.Point, "radius_mm", 0)
            for role, x, z, radius in part.pads:
                mark = probes.createPoint()
                mark.setPosition((x * 0.001, 2.5, z * 0.001))
                mark.setAttribValue("purpose", role)
                mark.setAttribValue("radius_mm", radius)
            contact = add_stash(root, "footprints", probes).createOutputNode(
                "attribwrangle", "seat_on_finished_surface"
            )
            contact.setInput(1, root.node("OUT_FITTING"))
            contact.setParms(
                {
                    "class": "point",
                    "snippet": """
vector p, uvw;
int prim = intersect(1, @P, {0,-3,0}, p, uvw);
i@hit = prim>=0;
if (i@hit) @P=p;
""",
                }
            )
            contact.createOutputNode("null", "OUT_PADS")
        if part.jets:
            marks = hou.Geometry()
            marks.addAttrib(hou.attribType.Point, "radius_mm", 0)
            for x, y, z, r in part.jets:
                point = marks.createPoint()
                point.setPosition((x * 0.001, y * 0.001, z * 0.001))
                point.setAttribValue("radius_mm", r)
            plumb = add_stash(root, "streams", marks).createOutputNode(
                "attribwrangle", "measure_drop"
            )
            plumb.setInput(1, root.node("OUT_FITTING"))
            plumb.setParms(
                {
                    "class": "point",
                    "snippet": """
vector from, to, uvw;
int tap = intersect(1, @P, {0, 2.5, 0}, from, uvw);
int drain = intersect(1, @P, {0, -2.5, 0}, to, uvw);
i@hit = tap >= 0 && drain >= 0;
if (i@hit) {
    @P = from;
    i@end_mm = int(rint(to.y * 1000.0));
}
""",
                }
            )
            plumb.createOutputNode("null", "OUT_WATER")
        if part.controls:
            clicks = hou.Geometry()
            for x, y in part.controls:
                clicks.createPoint().setPosition((x * 0.001, y * 0.001, 0.5))
            marks = add_stash(root, "panel_marks", clicks)
            project_grips(
                marks, root.node("OUT_FITTING"), "project_onto_controls", "OUT_HANDS"
            )
        if part.picture:
            width, low, high, z = part.picture
            gate = hou.Geometry()
            # Two opposite corners, in the fitting's own frame.
            for x, y in ((-width, low), (width, high)):
                gate.createPoint().setPosition((0.001 * x, 0.001 * y, 0.001 * z))
            add_stash(root, "aperture", gate).createOutputNode("null", "OUT_PICTURE")
        root.layoutChildren()
        output.setDisplayFlag(True)
        output.setRenderFlag(True)


def geometry(root, output, frame=None):
    node = root.node(output)
    if node is None:
        name = root.path().rsplit("/", 1)[-1].removeprefix("fit_")
        raise ValueError(
            f"Missing {root.path()}/{output}. Restore the node or compare with "
            f"a fresh scene built using --only {name}."
        )
    geo = node.geometry() if frame is None else node.geometryAtFrame(frame)
    if geo is None or node.errors() or node.warnings():
        raise ValueError((node.path(), node.errors(), node.warnings()))
    return geo


def position(point):
    return tuple(round(v * 1000) for v in point.position())


# Promote the current point positions on a private copy. The final network
# may have artist edits after the shade bake, including topology changes.
# This also works on existing scenes without adding or saving nodes.
def triangle_stream(geo):
    if geo.globPrims("@intrinsic:vertexcount!=3"):
        raise ValueError("The fitting output must be triangulated")
    promote = hou.sopNodeTypeCategory().nodeVerb("attribpromote")
    promote.setParms(
        {
            "inclass": 2,  # point
            "outclass": 3,  # vertex
            "inname": "P",
            "useoutname": 1,
            "outname": "export_position",
            "deletein": 0,
        }
    )
    mesh = hou.Geometry()
    promote.execute(mesh, [geo])
    positions = mesh.vertexFloatAttribValues("export_position")
    normals = mesh.vertexFloatAttribValues("N")
    exposure = mesh.vertexFloatAttribValues("exposure")
    finishes = mesh.primStringAttribValues("finish")
    count = len(finishes) * 3
    if not (len(positions) == len(normals) == count * 3 and len(exposure) == count):
        raise ValueError("Invalid vertex attributes on the finished mesh")

    materials = {name: i for i, name in enumerate(FINISHES)}

    def corner(v, material):
        start = 3 * v
        x, y, z = positions[start : start + 3]
        nx, ny, nz = unit(normals[start : start + 3])
        return (
            round(x * 1000),
            round(y * 1000),
            round(z * 1000),
            round(nx * 127),
            round(ny * 127),
            round(nz * 127),
            material,
            round(exposure[v] * 255),
        )

    # Preserve the game winding and first-use vertex order within each
    # movable partition. A material or shading seam needs its own vertex.
    for i, finish in enumerate(finishes):
        m = materials[finish]
        v = 3 * i
        yield corner(v + 2, m), corner(v + 1, m), corner(v, m)


def extract(node, drawing, frame=None):
    vertices, indices = [], []

    def read(output):
        return geometry(node, output, frame)

    def append_mesh(output):
        geo = read(output)
        start = len(vertices)
        local = {}
        for corners in triangle_stream(geo):
            indices.append(
                tuple(local.setdefault(v, start + len(local)) for v in corners)
            )
        vertices.extend(local)

    append_mesh("OUT_FITTING")
    chair = None
    if drawing.chair:
        grips = read("OUT_REST").points()
        if len(grips) != 2 or not all(p.attribValue("hit") for p in grips):
            raise ValueError(f"Missed the backrest in {drawing.name}")
        separate = drawing.chair[0] != 0
        chair = {
            "vertex": len(vertices) if separate else 0,
            "triangle": len(indices) if separate else 0,
            "pull": drawing.chair[3],
            "grips": [position(p) for p in grips],
        }
        if separate:
            append_mesh("OUT_CHAIR")
    wall = None
    if drawing.wall is not None:
        wall = {"vertex": len(vertices), "triangle": len(indices)}
        append_mesh("OUT_WALL")
    drive = None
    if drawing.drive:
        (axis,) = read("OUT_DRIVE").points()
        drive = {
            "pivot": position(axis),
            "axis": axis.attribValue("axis"),
            "rpm": axis.attribValue("rpm"),
            "vertex": len(vertices),
            "triangle": len(indices),
        }
        append_mesh("OUT_SPINDLE")
    slide = None
    if drawing.slide:
        (handle,) = read("OUT_SLIDE").points()
        if not handle.attribValue("hit"):
            raise ValueError(f"Missed slide handle in {drawing.name}")
        slide = {
            "grip": position(handle),
            "rise": handle.attribValue("rise_mm"),
            "extension": handle.attribValue("extension_mm"),
            "vertex": len(vertices),
            "triangle": len(indices),
        }
        append_mesh("OUT_PANEL")
    if len(vertices) > 65535:
        raise ValueError(f"Too many vertices in {drawing.name}")
    rows = []
    for point in read("OUT_SHELVES").points():
        x, y, z = position(point)
        w, d, h = point.attribValue("clear_mm")
        if x != 0:
            raise ValueError(f"Off-centre support in {drawing.name}")
        rows.append([y, w, z, d, h])
    rows.sort()
    anchors = read("OUT_CONTACT").points()
    if len(anchors) > 1:
        raise ValueError(f"Ambiguous body contact for {drawing.name}")
    contact = None
    if anchors:
        point = anchors[0]
        contact = [
            point.attribValue("purpose"),
            *position(point),
            point.attribValue("quarter_turns"),
        ]
    data = bytearray()
    for v in vertices:
        data.extend(VERTEX.pack(*v))
    for f in indices:
        data.extend(TRIANGLE.pack(*f))
    info = {
        "name": drawing.name,
        "footprint": [drawing.width, drawing.depth],
        "vertices": len(vertices),
        "triangles": len(indices),
        "trays": rows,
        "contact": contact,
    }
    if drawing.diffusers:
        lights = []
        for p in read("OUT_LIGHTS").points():
            if not p.attribValue("hit"):
                raise ValueError(f"Missing shade in {drawing.name}")
            lights.append(
                [
                    p.attribValue("mode"),
                    *(
                        round(v * 1000)
                        for bound in ("lower", "upper")
                        for v in p.attribValue(bound)
                    ),
                ]
            )
        info["lights"] = lights
    if contact and contact[0] == "stand":
        (mark,) = read("OUT_ENTRY").points()
        info["sill"] = [round(v) for v in mark.attribValue("sill_mm")]
    if chair:
        info["chair"] = chair
    if wall:
        info["wall"] = wall
    if drive:
        info["drive"] = drive
    if slide:
        info["slide"] = slide
    if drawing.controls:
        grips = read("OUT_HANDS").points()
        if len(grips) != 2 or not all(p.attribValue("hit") for p in grips):
            raise ValueError(f"Missed the panel in {drawing.name}")
        info["controls"] = [position(p) for p in grips]
    if drawing.pads:
        pads = read("OUT_PADS").points()
        if not all(p.attribValue("hit") for p in pads):
            raise ValueError(f"Unsupported contact in {drawing.name}")
        info["pads"] = [
            [p.attribValue("purpose"), *position(p), p.attribValue("radius_mm")]
            for p in pads
        ]
    if drawing.jets:
        jets = read("OUT_WATER").points()
        if not all(p.attribValue("hit") for p in jets):
            raise ValueError(f"Open water course in {drawing.name}")
        info["jets"] = [
            [*position(p), p.attribValue("end_mm"), p.attribValue("radius_mm")]
            for p in jets
        ]
    if drawing.picture:
        gate = read("OUT_PICTURE")
        (x, lo, z), (width, hi, depth) = map(position, gate.points())
        if x != -width or depth != z:
            raise ValueError(f"Off-axis picture in {drawing.name}")
        info["picture"] = [width, lo, hi, z]
    return info, data


def check_travel(root, drawing, info, data):
    """Match the animated guide to the exact runtime travel, in metres."""
    if "chair" in info:
        part = "OUT_CHAIR" if drawing.chair[0] else "OUT_FITTING"
        guide, scene = "preview_pull", "CHAIR_PREVIEW"
        travel = (0, 0, info["chair"]["pull"])
    else:
        part, guide, scene = "OUT_PANEL", "preview_slide", "PANEL_PREVIEW"
        slide = info["slide"]
        travel = (0, slide["rise"], slide["extension"])
    # Sample the guide at fixed times without moving the artist's playhead.
    shut = geometry(root, part).pointFloatAttribValues("P")
    worst = 0.0
    for t, amount in [(0, 0.0), (0.5, 0.5), (1, 1.0), (1.5, 0.5), (2, 0.0)]:
        frame = hou.timeToFrame(t)
        live = geometry(root, guide, frame).pointFloatAttribValues("P")
        error = max(
            abs(a - b - d * amount * 0.001)
            for a, b, d in zip(live, shut, travel * (len(shut) // 3), strict=True)
        )
        if error > 1e-5 or not geometry(root, scene, frame).pointCount():
            raise ValueError(f"Guide drifts by {error} m in {drawing.name}")
        worst = max(worst, error)
        if extract(root, drawing, frame) != (info, data):
            raise ValueError(f"Animated preview contaminated {drawing.name} export")
    print(
        f"{drawing.name} travel {travel} mm: {len(shut) // 3} points, peak {worst * 1e6:.3f} um"
    )


def compile_kit(drawings, reused, *, inspect=validate):
    def fitting(drawing):
        if drawing.name in reused:
            return reused[drawing.name]
        root = hou.node("/obj/fit_" + drawing.name)
        if root is None:
            raise ValueError(f"Missing fitting {drawing.name}")
        info, data = extract(root, drawing)
        if "slide" in info or "chair" in info:
            check_travel(root, drawing, info, data)
        return info, data

    result = batch.pack_parts(fitting(d) for d in drawings)
    # Check interfaces across the whole library, including reused neighbours.
    inspect(result, drawings)
    return result


def publish(out, result, verify):
    if verify:
        if out.read_bytes() != result:
            raise ValueError(f"Fittings have drifted from {out}")
    else:
        batch.replace_if_changed(out, result)


_live = ValidationSession()


@lru_cache(maxsize=1)
def _live_drawings(factory):
    """The loaded recipe is constant while editing nodes in a live scene."""
    return tuple(factory())


def export_selected(out, *, verify=False):
    """Export the live selection to an explicit draft, without reloading the scene."""
    if not IN_HOUDINI:
        raise RuntimeError("Run export_selected inside Houdini")
    selected = set()
    for node in hou.selectedNodes():
        path = node.path()
        owner = path.split("/", 3)
        if len(owner) < 3 or owner[1] != "obj" or not owner[2].startswith("fit_"):
            raise ValueError(f"Selection outside a fitting: {path}")
        selected.add(owner[2].removeprefix("fit_"))
    if not selected:
        raise ValueError("Select a fitting or one of its nodes")

    out = Path(out).expanduser().resolve()
    drawings = _live_drawings(catalogue)
    names = [d.name for d in drawings]
    reused = batch.reuse_others(out, names, selected)
    result = compile_kit(drawings, reused, inspect=_live.validate)
    publish(out, result, verify)
    return tuple(name for name in names if name in selected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument(
        "--from-scene", type=Path, help="Read fittings from an edited scene"
    )
    source.add_argument("--scene", type=Path, help="Save an editable Houdini scene")
    parser.add_argument("--out", type=Path, default=batch.KIT)
    parser.add_argument(
        "--verify",
        action="store_true",
        help="Recook all or selected fittings, validate the kit and compare with --out",
    )
    parser.add_argument(
        "--only", metavar="NAME", nargs="+",
        help="Cook or edit named fittings, keeping the rest of the draft or shipped kit",
    )
    parser.add_argument(
        "--full", action="store_true", help="Recook all fittings even on cache hits"
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="List affected fittings without starting Houdini",
    )
    parser.add_argument(
        "--hython", type=Path, help="Choose a specific Houdini installation from Python"
    )
    args = parser.parse_args()
    out = args.out.resolve()
    executable = (
        Path(sys.executable).resolve() if IN_HOUDINI else batch.hython_path(args.hython)
    )
    drawings = catalogue()
    keys = batch.recipe_keys(drawings, executable)
    if args.only:
        if args.full:
            parser.error("--full and --only select different scopes")
        try:
            result, reused = None, batch.reuse_others(out, keys, args.only)
        except (OSError, ValueError) as exc:
            parser.error(str(exc))
    elif args.full or args.verify or args.from_scene or args.scene:
        result, reused = None, {}
    else:
        result, reused = batch.read_cache(batch.CACHE, keys)
    names = [name for name in keys if result is None and name not in reused]
    if args.dry_run:
        print(f"Cook {len(names)}, reuse {len(keys) - len(names)}", *names)
        return
    if names and not IN_HOUDINI:
        return batch.run_hython(executable, sys.argv[1:])

    assembled = result is None
    if assembled:
        if args.from_scene:
            hou.hipFile.load(str(args.from_scene.resolve()), suppress_save_prompt=True)
        elif names:
            build(drawings, reused)
        result = compile_kit(drawings, reused)
    try:
        publish(out, result, args.verify)
    except ValueError as exc:
        parser.error(str(exc))
    if args.scene:
        args.scene.parent.mkdir(parents=True, exist_ok=True)
        hou.hipFile.save(str(args.scene.resolve()), save_to_recent_files=False)
    if assembled and not args.from_scene and not args.only:
        batch.replace_if_changed(batch.CACHE, batch.cache_bytes(keys, result))
    print(f"Cooked {len(names)}, reused {len(keys) - len(names)}", *names)
    print(
        hou.applicationVersionString() if IN_HOUDINI else "Local cache",
        len(result),
        hashlib.sha256(result).hexdigest(),
        out,
    )


if __name__ == "__main__":
    main()
