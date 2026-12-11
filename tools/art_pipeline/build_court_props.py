"""Build the courtyard condenser and market crates as metre-scale glTF 2.0 binaries.

Supports beveled boxes, vertical vertex AO (COLOR_0), and shared PBR trim textures.
"""

import argparse
import json
import math
import struct
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FULL_UV = (0.0, 0.0, 1.0, 1.0)


def subtract(a, b):
    return tuple(x - y for x, y in zip(a, b, strict=True))


def unit(a):
    length = math.hypot(*a)
    if length < 1e-8:
        return (0.0, 1.0, 0.0)
    return tuple(x / length for x in a)


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


class Model:
    def __init__(self, name, inputs, *, use_shared_pbr=True):
        self.name = name
        self.inputs = inputs
        self.use_shared_pbr = use_shared_pbr
        self.binary = bytearray()
        self.views = []
        self.accessors = []
        self.images = []
        self.image_uris = {}
        self.materials = []
        self.faces = defaultdict(list)
        self.meshes_raw = defaultdict(lambda: {"verts": [], "indices": []})

    def view(self, data, target=None):
        self.binary.extend(bytes((-len(self.binary)) % 4))
        view = {"buffer": 0, "byteOffset": len(self.binary), "byteLength": len(data)}
        if target is not None:
            view["target"] = target
        self.views.append(view)
        self.binary.extend(data)
        return len(self.views) - 1

    def texture_uri(self, uri):
        if uri in self.image_uris:
            return {"index": self.image_uris[uri]}
        mime = "image/ktx2" if uri.endswith(".ktx2") else "image/png"
        idx = len(self.images)
        self.images.append({"uri": uri, "mimeType": mime})
        self.image_uris[uri] = idx
        return {"index": idx}

    def texture(self, filename):
        data = (self.inputs / filename).read_bytes()
        if data.startswith(b"\xff\xd8\xff"):
            mime = "image/jpeg"
        elif data.startswith(b"\x89PNG\r\n\x1a\n"):
            mime = "image/png"
        else:
            raise ValueError(f"Expected JPEG or PNG texture {filename}")
        self.images.append(
            {"name": filename, "mimeType": mime, "bufferView": self.view(data)}
        )
        return {"index": len(self.images) - 1}

    def material(
        self,
        name,
        rgb,
        roughness,
        metal=0.0,
        base=None,
        normal=None,
        arm=None,
        pbr_trim=None,
    ):
        pbr = {
            "baseColorFactor": [*rgb, 1.0],
            "roughnessFactor": roughness,
            "metallicFactor": metal,
        }
        mat = {"name": name, "pbrMetallicRoughness": pbr}
        if base:
            pbr["baseColorTexture"] = self.texture(base)
        if normal:
            mat["normalTexture"] = {**self.texture(normal), "scale": 0.65}
        if arm:
            packed = self.texture(arm)
            mat["occlusionTexture"] = {**packed, "strength": 0.60}
            pbr["metallicRoughnessTexture"] = packed
            pbr["roughnessFactor"] = 1.0
        elif pbr_trim and self.use_shared_pbr:
            pbr["baseColorTexture"] = self.texture_uri(f"../shared_pbr/{pbr_trim}-Diffuse.ktx2")
            mat["normalTexture"] = {
                **self.texture_uri(f"../shared_pbr/{pbr_trim}-nor_gl.ktx2"),
                "scale": 0.70,
            }
            packed = self.texture_uri(f"../shared_pbr/{pbr_trim}-arm.ktx2")
            mat["occlusionTexture"] = {**packed, "strength": 0.70}
            pbr["metallicRoughnessTexture"] = packed
            pbr["roughnessFactor"] = 1.0
            pbr["metallicFactor"] = 1.0 if pbr_trim in ("bare-steel", "brushed-aluminum", "copper", "brass") else metal
        self.materials.append(mat)
        return len(self.materials) - 1

    def quad(self, mat, points, uv=FULL_UV):
        texcoords = [(uv[0], uv[3]), (uv[2], uv[3]), (uv[2], uv[1]), (uv[0], uv[1])]
        right, up = subtract(points[1], points[0]), subtract(points[3], points[0])
        normal = unit(cross(right, up))
        tangent = (*unit(right), -1.0)
        self.faces[mat].append(
            [(p, normal, tangent, t) for p, t in zip(points, texcoords, strict=True)]
        )

    def box(self, mat, center, size, uv=FULL_UV):
        self.beveled_box(mat, center, size, uv=uv, bevel=0.0)

    def beveled_box(self, mat, center, size, uv=FULL_UV, bevel=0.008):
        x, y, z = center
        dx, dy, dz = (v / 2.0 for v in size)
        b = min(bevel, dx * 0.4, dy * 0.4, dz * 0.4)
        if b < 0.0008:
            left, right = x - dx, x + dx
            low, high = y - dy, y + dy
            back, front = z - dz, z + dz
            a, b_pt = (left, low, front), (right, low, front)
            c, d = (right, high, front), (left, high, front)
            e, f = (right, low, back), (left, low, back)
            g, h = (left, high, back), (right, high, back)
            for face in [
                (a, b_pt, c, d),
                (e, f, g, h),
                (b_pt, e, h, c),
                (f, a, d, g),
                (d, c, h, g),
                (f, e, b_pt, a),
            ]:
                self.quad(mat, face, uv)
            return

        # Indexed chamfered/beveled box with welded bevel vertices (verts/tris <= 1.2)
        # 6 inset face rectangles + 12 bevel quads + 8 corner triangles = 24 verts / 44 tris
        ix, iy, iz = dx - b, dy - b, dz - b
        # 24 vertices: 4 per face, slightly inset by `b`, positioned on outer box planes
        # Face order: +Z, -Z, +X, -X, +Y, -Y
        face_defs = [
            # (+Z front)
            ((0, 0, 1), (1, 0, 0), [
                (x - ix, y - iy, z + dz),
                (x + ix, y - iy, z + dz),
                (x + ix, y + iy, z + dz),
                (x - ix, y + iy, z + dz),
            ]),
            # (-Z back)
            ((0, 0, -1), (-1, 0, 0), [
                (x + ix, y - iy, z - dz),
                (x - ix, y - iy, z - dz),
                (x - ix, y + iy, z - dz),
                (x + ix, y + iy, z - dz),
            ]),
            # (+X right)
            ((1, 0, 0), (0, 0, -1), [
                (x + dx, y - iy, z + iz),
                (x + dx, y - iy, z - iz),
                (x + dx, y + iy, z - iz),
                (x + dx, y + iy, z + iz),
            ]),
            # (-X left)
            ((-1, 0, 0), (0, 0, 1), [
                (x - dx, y - iy, z - iz),
                (x - dx, y - iy, z + iz),
                (x - dx, y + iy, z + iz),
                (x - dx, y + iy, z - iz),
            ]),
            # (+Y top)
            ((0, 1, 0), (1, 0, 0), [
                (x - ix, y + dy, z + iz),
                (x + ix, y + dy, z + iz),
                (x + ix, y + dy, z - iz),
                (x - ix, y + dy, z - iz),
            ]),
            # (-Y bottom)
            ((0, -1, 0), (1, 0, 0), [
                (x - ix, y - dy, z - iz),
                (x + ix, y - dy, z - iz),
                (x + ix, y - dy, z + iz),
                (x - ix, y - dy, z + iz),
            ]),
        ]

        mesh = self.meshes_raw[mat]
        base_idx = len(mesh["verts"])
        uv_corners = [(uv[0], uv[3]), (uv[2], uv[3]), (uv[2], uv[1]), (uv[0], uv[1])]
        for (nx, ny, nz), (tx, ty, tz), pts in face_defs:
            # Smooth slightly toward center on bevel corners while preserving outward orientation
            for p, t in zip(pts, uv_corners, strict=True):
                vx, vy, vz = p[0] - x, p[1] - y, p[2] - z
                ln = unit((nx + vx * 0.15, ny + vy * 0.15, nz + vz * 0.15))
                mesh["verts"].append((p, ln, (tx, ty, tz, -1.0), t))

        # Helper for vertex index: face_id * 4 + corner
        # Front(0): 0(-x,-y),1(+x,-y),2(+x,+y),3(-x,+y)
        # Back(1):  4(+x,-y),5(-x,-y),6(-x,+y),7(+x,+y)
        # Right(2): 8(+z,-y),9(-z,-y),10(-z,+y),11(+z,+y)
        # Left(3):  12(-z,-y),13(+z,-y),14(+z,+y),15(-z,+y)
        # Top(4):   16(-x,+z),17(+x,+z),18(+x,-z),19(-x,-z)
        # Bot(5):   20(-x,-z),21(+x,-z),22(+x,+z),23(-x,+z)
        def add_quad(i0, i1, i2, i3):
            mesh["indices"].extend([
                base_idx + i0, base_idx + i1, base_idx + i2,
                base_idx + i0, base_idx + i2, base_idx + i3,
            ])

        def add_tri(i0, i1, i2):
            mesh["indices"].extend([base_idx + i0, base_idx + i1, base_idx + i2])

        for f in range(6):
            add_quad(f * 4, f * 4 + 1, f * 4 + 2, f * 4 + 3)

        # 12 bevel edge quads
        add_quad(3, 2, 17, 16)    # Front-Top
        add_quad(23, 22, 1, 0)    # Front-Bot
        add_quad(1, 8, 11, 2)     # Front-Right
        add_quad(13, 0, 3, 14)    # Front-Left
        add_quad(7, 6, 19, 18)    # Back-Top
        add_quad(21, 20, 5, 4)    # Back-Bot
        add_quad(9, 4, 7, 10)     # Back-Right
        add_quad(5, 12, 15, 6)    # Back-Left
        add_quad(11, 10, 18, 17)  # Right-Top
        add_quad(22, 21, 9, 8)    # Right-Bot
        add_quad(15, 14, 16, 19)  # Left-Top
        add_quad(20, 23, 13, 12)  # Left-Bot

        # 8 corner triangles
        add_tri(2, 11, 17)
        add_tri(3, 16, 14)
        add_tri(1, 22, 8)
        add_tri(0, 13, 23)
        add_tri(7, 18, 10)
        add_tri(6, 15, 19)
        add_tri(4, 9, 21)
        add_tri(5, 20, 12)

    def accessor(self, rows, shape, code, component, target, bounds=False):
        blob = b"".join(struct.pack("<" + code * len(row), *row) for row in rows)
        spec = {
            "bufferView": self.view(blob, target),
            "componentType": component,
            "count": len(rows),
            "type": shape,
        }
        if bounds:
            spec.update(
                min=[min(col) for col in zip(*rows)],
                max=[max(col) for col in zip(*rows)],
            )
        self.accessors.append(spec)
        return len(self.accessors) - 1

    def write(self, folder, *, configure_scene=None):
        all_mats = sorted(set(self.faces.keys()) | set(self.meshes_raw.keys()))
        # Compute model-wide min_y for consistent bottom-up vertical vertex AO
        all_ys = [
            v[0][1]
            for m in all_mats
            for v in ([vv for f in self.faces[m] for vv in f] + self.meshes_raw[m]["verts"])
        ]
        min_y = min(all_ys) if all_ys else 0.0

        primitives = []
        total_tris = 0
        for mat in all_mats:
            faces = self.faces.get(mat, [])
            raw = self.meshes_raw.get(mat, {"verts": [], "indices": []})
            vertices = [v for face in faces for v in face]
            base_offset = len(vertices)
            indices = [4 * n + i for n in range(len(faces)) for i in (0, 1, 2, 0, 2, 3)]
            vertices.extend(raw["verts"])
            indices.extend(base_offset + i for i in raw["indices"])
            if not vertices or not indices:
                continue

            total_tris += len(indices) // 3
            material = self.materials[mat]
            textured = "baseColorTexture" in material["pbrMetallicRoughness"]
            attrs = {}
            for i, (key, shape) in enumerate(
                [
                    ("POSITION", "VEC3"),
                    ("NORMAL", "VEC3"),
                    ("TANGENT", "VEC4"),
                    ("TEXCOORD_0", "VEC2"),
                ]
            ):
                if key == "TANGENT" and "normalTexture" not in material:
                    continue
                if key == "TEXCOORD_0" and not textured:
                    continue
                attrs[key] = self.accessor(
                    [v[i] for v in vertices], shape, "f", 5126, 34962, bounds=i == 0
                )
            # Bake vertical + cavity vertex AO into COLOR_0
            ao_colors = []
            for pos, nrm, _, _ in vertices:
                h = min(max((pos[1] - min_y) / 0.25, 0.0), 1.0)
                ao = (0.68 + 0.32 * h) * (0.90 + 0.10 * min(max(nrm[1], -1.0), 1.0))
                ao = min(max(ao, 0.60), 1.0)
                ao_colors.append((ao, ao, ao, 1.0))
            attrs["COLOR_0"] = self.accessor(ao_colors, "VEC4", "f", 5126, 34962)

            idx_rows = [(i,) for i in indices]
            primitives.append(
                {
                    "attributes": attrs,
                    "indices": self.accessor(idx_rows, "SCALAR", "H", 5123, 34963),
                    "material": mat,
                }
            )
        doc = {
            "asset": {"version": "2.0", "generator": "Survival Lab court prop builder v2"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": self.name, "mesh": 0}],
            "meshes": [{"name": self.name, "primitives": primitives}],
            "materials": self.materials,
            "textures": [{"sampler": 0, "source": i} for i in range(len(self.images))],
            "samplers": [
                {"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}
            ],
            "images": self.images,
            "bufferViews": self.views,
            "accessors": self.accessors,
            "buffers": [{"byteLength": len(self.binary)}],
        }
        if configure_scene is not None:
            configure_scene(doc)
        header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
        header += b" " * ((-len(header)) % 4)
        self.binary.extend(bytes((-len(self.binary)) % 4))
        content = (
            struct.pack("<I4s", len(header), b"JSON")
            + header
            + struct.pack("<I4s", len(self.binary), b"BIN\0")
            + self.binary
        )
        path = folder / (self.name + ".glb")
        path.write_bytes(struct.pack("<4sII", b"glTF", 2, len(content) + 12) + content)
        print(f"{path.name}  {total_tris} triangles  {path.stat().st_size} bytes")


def condenser(inputs):
    m = Model("courtyard-condenser", inputs)
    enamel = m.material("Grey olive powdercoat", (0.32, 0.34, 0.27), 0.78, 0.15, pbr_trim="painted-metal")
    zinc = m.material("Folded galvanized lip", (0.43, 0.45, 0.40), 0.58, 0.52, pbr_trim="bare-steel")
    dark = m.material("Rubber and recessed fins", (0.047, 0.052, 0.050), 0.90, pbr_trim="rubber")
    copper = m.material("Service line copper", (0.36, 0.15, 0.073), 0.55, 0.60, pbr_trim="copper")
    fan = m.material(
        "Fan and wire guard, image-generated albedo",
        (1, 1, 1),
        0.68,
        0.18,
        base="condenser-front.jpg",
    )
    for x in (-0.30, 0.30):
        m.beveled_box(dark, (x, 0.024, 0), (0.12, 0.048, 0.34), bevel=0.006)
        m.beveled_box(zinc, (x, 0.063, 0), (0.14, 0.030, 0.43), bevel=0.005)
    m.beveled_box(enamel, (0, 0.441, 0), (0.882, 0.726, 0.426), bevel=0.008)
    m.beveled_box(zinc, (0, 0.819, 0), (0.91, 0.042, 0.47), bevel=0.006)
    m.quad(
        fan,
        [
            (-0.425, 0.087, 0.215),
            (0.284, 0.087, 0.215),
            (0.284, 0.796, 0.215),
            (-0.425, 0.796, 0.215),
        ],
    )
    m.beveled_box(enamel, (0.361, 0.44, 0.218), (0.136, 0.704, 0.016), bevel=0.003)
    for y in (0.205, 0.245, 0.285, 0.67):
        m.beveled_box(zinc, (0.359, y, 0.230), (0.089, 0.013, 0.010), bevel=0.002)
    for side in (-1, 1):
        m.beveled_box(dark, (side * 0.444, 0.453, 0), (0.006, 0.528, 0.318), bevel=0.001)
        for i in range(12):
            m.beveled_box(zinc, (side * 0.448, 0.210 + i * 0.043, 0), (0.012, 0.016, 0.317), bevel=0.002)
    m.beveled_box(dark, (0, 0.46, -0.216), (0.681, 0.506, 0.008), bevel=0.001)
    for i in range(12):
        m.beveled_box(enamel, (-0.316 + i * 0.057, 0.46, -0.225), (0.020, 0.50, 0.012), bevel=0.002)
    m.beveled_box(copper, (0.292, 0.161, -0.225), (0.096, 0.024, 0.017), bevel=0.003)
    return m


def crate_level(m, timber, nail, level):
    ox = 0 if level == 0 else 0.013
    oz = 0 if level == 0 else -0.008
    w, d = (0.68, 0.48) if level == 0 else (0.62, 0.435)
    y = level * 0.30

    def board(center, size, index):
        u = 0.035 + ((index * 13 + level * 11) % 35) / 100
        v = 0.029 + 0.125 * ((index + level * 3) % 7)
        m.beveled_box(
            timber,
            (ox + center[0], y + center[1], oz + center[2]),
            size,
            (u, v, u + 0.53, v + 0.058),
            bevel=0.003,
        )

    for i in range(5):
        board(
            (0, 0.012, (i - 2) * (d - 0.038) / 5),
            (w - 0.045, 0.024, (d - 0.038) / 5 - 0.006),
            i,
        )
    for sx in (-1, 1):
        for sz in (-1, 1):
            board(
                (sx * (w / 2 - 0.045), 0.151, sz * (d / 2 - 0.044)),
                (0.048, 0.298, 0.045),
                4 + sx + sz,
            )
    for row, cy in enumerate((0.065, 0.155, 0.255)):
        for sign in (-1, 1):
            z = sign * (d / 2 - 0.009)
            board((0, cy, z), (w, 0.073, 0.018), row * 2 + sign + 3)
            for x in (-w / 2 + 0.044, w / 2 - 0.044):
                m.beveled_box(
                    nail,
                    (ox + x, y + cy, oz + sign * (d / 2 - 0.0005)),
                    (0.007, 0.009, 0.001),
                    bevel=0.0,
                )
            h = 0.044 if row == 2 else 0.073
            board(
                (sign * (w / 2 - 0.01), cy + (0.014 if row == 2 else 0), 0),
                (0.02, h, d - 0.038),
                row + 5 - sign,
            )


def market_crates(inputs):
    m = Model("market-crates", inputs)
    timber = m.material(
        "Weathered slats, Poly Haven CC0",
        (1.0, 0.94, 0.84),
        1.0,
        0.0,
        base="wood-planks-diff.jpg",
        normal="wood-planks-nor_gl.jpg",
        arm="wood-planks-arm.jpg",
    )
    nail = m.material("Oxidized nailheads", (0.12, 0.135, 0.13), 0.68, 0.38, pbr_trim="bare-steel")
    for level in range(2):
        crate_level(m, timber, nail, level)
    return m


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--inputs", type=Path, default=Path(__file__).parent / "inputs")
    cli.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = cli.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for make in (condenser, market_crates):
        make(args.inputs).write(args.output)
