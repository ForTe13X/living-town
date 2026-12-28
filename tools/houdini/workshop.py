"""Cook the original town kit with hython. See README.md for the two workflows."""

import argparse
import hashlib
import json
import os
import sys
import tempfile
from pathlib import Path

import hou

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE))

from fittings import catalogue
from gauges import HEADER, MAGIC, TRIANGLE, VERTEX, validate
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


def build():
    for i, part in enumerate(catalogue()):
        root = hou.node("/obj").createNode(
            "geo", "fit_" + part.name, run_init_scripts=False
        )
        root.setParms({"tx": (i % 4) * 2.2, "tz": (i // 4) * 2.6})
        root.setPosition(hou.Vector2((i % 4) * 3, -(i // 4) * 2))
        merge = root.createNode("merge", "assembled")
        for r in sorted({p.edge for p in part.parts}):
            blanks = stock([p for p in part.parts if p.edge == r])
            cut = add_stash(root, f"stock_{r:02d}mm", blanks)
            if r:
                cut = cut.createOutputNode("polybevel::3.0", f"ease_{r:02d}mm")
                cut.setParms({"offset": r * 0.001, "divisions": 2 if r >= 12 else 1})
            merge.setNextInput(cut)
        tr = merge.createOutputNode("divide", "triangle_list")
        tr.setParms({"convex": 1, "usemaxsides": 1, "numsides": 3})
        normal = tr.createOutputNode("normal", "split_hard_edges")
        normal.parm("cuspangle").set(49.0)
        ambient = normal.createOutputNode("attribwrangle", "bake_contact")
        ambient.setParms({"class": "vertex", "snippet": CONTACT})
        output = ambient.createOutputNode("null", "OUT_FITTING")
        output.setColor(hou.Color((0.21, 0.58, 0.38)))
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
        add_stash(root, "body_contact", attachment).createOutputNode(
            "null", "OUT_CONTACT"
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


def geometry(node):
    node.cook(force=True)
    geo = node.geometry()
    if geo is None or node.errors() or node.warnings():
        raise ValueError((node.path(), node.errors(), node.warnings()))
    return geo


def position(point):
    return tuple(round(v * 1000) for v in point.position())


def extract(node, drawing):
    geo = geometry(node.node("OUT_FITTING"))
    vertices, indices = {}, []
    materials = list(FINISHES)
    for tri in geo.prims():
        mat = materials.index(tri.attribValue("finish"))
        corners = []
        for corner in reversed(tri.vertices()):
            p = position(corner.point())
            n = tuple(round(v * 127) for v in unit(corner.attribValue("N")))
            shade = round(corner.attribValue("exposure") * 255)
            corners.append((*p, *n, mat, shade))
        indices.append(tuple(vertices.setdefault(v, len(vertices)) for v in corners))
    if len(vertices) > 65535:
        raise ValueError(f"Too many vertices in {drawing.name}")
    rows = []
    for point in geometry(node.node("OUT_SHELVES")).points():
        x, y, z = position(point)
        w, d, h = point.attribValue("clear_mm")
        if x != 0:
            raise ValueError(f"Off-centre support in {drawing.name}")
        rows.append([y, w, z, d, h])
    rows.sort()
    anchors = geometry(node.node("OUT_CONTACT")).points()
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
    if drawing.picture:
        gate = geometry(node.node("OUT_PICTURE"))
        (x, lo, z), (width, hi, depth) = map(position, gate.points())
        if x != -width or depth != z:
            raise ValueError(f"Off-axis picture in {drawing.name}")
        info["picture"] = [width, lo, hi, z]
    return info, data


def compile_kit():
    chunks = bytearray()
    manifest = {"finishes": list(FINISHES.items()), "models": []}
    for drawing in catalogue():
        root = hou.node("/obj/fit_" + drawing.name)
        if root is None:
            raise ValueError(f"Missing fitting {drawing.name}")
        info, data = extract(root, drawing)
        manifest["models"].append(info)
        chunks.extend(data)
        print(
            f"{info['name']} {info['vertices']} vertices {info['triangles']} triangles {len(info['trays'])} decks"
        )
    header = json.dumps(manifest, separators=(",", ":")).encode("utf-8")
    return HEADER.pack(MAGIC, len(header)) + header + chunks


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--from-scene", type=Path)
    source.add_argument("--scene", type=Path, help="Save an editable local catalog")
    parser.add_argument(
        "--out", type=Path, default=ROOT / "assets/kits/geometry/town-fittings-v1.bin"
    )
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args()
    if args.from_scene:
        hou.hipFile.load(str(args.from_scene.resolve()), suppress_save_prompt=True)
    else:
        build()
    result = compile_kit()
    validate(result, catalogue())
    out = args.out.resolve()
    if args.verify:
        if out.read_bytes() != result:
            raise SystemExit(f"Fittings have drifted from {out}")
    elif not out.exists() or out.read_bytes() != result:
        out.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=out.parent, delete=False) as f:
            pending = Path(f.name)
        try:
            pending.write_bytes(result)
            os.replace(pending, out)
        finally:
            pending.unlink(missing_ok=True)
    print(
        hou.applicationVersionString(),
        len(result),
        hashlib.sha256(result).hexdigest(),
        out,
    )
    if args.scene:
        args.scene.parent.mkdir(parents=True, exist_ok=True)
        hou.hipFile.save(str(args.scene.resolve()), save_to_recent_files=False)


if __name__ == "__main__":
    main()
