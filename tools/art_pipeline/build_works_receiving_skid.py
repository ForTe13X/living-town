"""Build the original two-tier warehouse skid as self-contained binary glTF.

The origin is on the floor. Positive Y is up and +Z faces into receiving.
All five top boards have a continuous 0.120 by 0.880 m plane at Y=.144.
Run with the Python standard library. Output defaults to the game model directory.
"""

from argparse import ArgumentParser
from collections import defaultdict
import json
from math import cos, pi, sin, sqrt
from pathlib import Path
from random import Random
from struct import pack
from zlib import compress, crc32


TOP = .144
DECK_BOTTOM = .121
BOARD_LENGTH = .880
BOARD_WIDTH = .120
CENTRES = (-.310, -.155, 0.0, .155, .310)
BEARERS = (-.327, 0.0, .327)
RUNNERS = (-.260, 0.0, .260)
GRAIN_W = 384
GRAIN_H = 384
STRIP_W = 48
TAN = (155, 119, 76)
BOARD_TONES = ((170, 134, 88), (153, 120, 81), (162, 126, 85), (178, 142, 98), (149, 116, 78))


def linear(value):
    s = value / 255.0
    return s / 12.92 if s < .04045 else ((s + .055) / 1.055) ** 2.4


def color(rgb, shade=1.0):
    return (*[max(0.0, min(1.0, linear(v) * shade)) for v in rgb], 1.0)


def normal(a, b, c):
    x, y, z = (b[i] - a[i] for i in range(3))
    u, v, w = (c[i] - a[i] for i in range(3))
    n = (y * w - z * v, z * u - x * w, x * v - y * u)
    scale = sqrt(sum(k * k for k in n))
    return tuple(k / scale for k in n)


def atlas_strip(index):
    lo = (index * STRIP_W + 2) / GRAIN_W
    hi = ((index + 1) * STRIP_W - 2) / GRAIN_W
    return [(lo, .004), (lo, .996), (hi, .996), (hi, .004)]


def plank_grain():
    rng = Random(517213)
    boards = [*BOARD_TONES, (138, 109, 75), (146, 116, 79), (128, 100, 68)]
    knot_locations = [(.22 + rng.random() * .53, .23 + rng.random() * .52) for _ in boards]
    waves = [rng.random() * 6.283 for _ in boards]
    rows = bytearray()
    for y in range(GRAIN_H):
        v = y / (GRAIN_H - 1)
        rows.append(0)
        for x in range(GRAIN_W):
            board, local_x = divmod(x, STRIP_W)
            u = local_x / (STRIP_W - 1)
            kx, ky = knot_locations[board]
            phase = waves[board]
            knot = sqrt(((u - kx) * 1.0)**2 + ((v - ky) * 3.4)**2)
            sway = .035 * sin(10 * v + phase) + .014 * sin(28 * v - phase)
            fibre = 6 * sin(53 * (u + sway) + phase) + 3 * sin(137 * (u + sway))
            ends = -13 * max(0.0, (0.14 - min(v, 1 - v)) / 0.14)
            stain = -17 * max(0.0, 1 - knot * 4.7)
            rings = 4 * sin(112 * knot) * max(0.0, 1 - knot * 3.6)
            edge = 8 * max(0.0, (.10 - min(u, 1 - u)) / .10)
            wear = 9 * max(0.0, 1 - abs(v - .045) * 20) * (.5 + .5 * sin(38 * u + phase))
            shift = fibre + ends + stain + rings + edge + wear + rng.randrange(-3, 4)
            if board < len(CENTRES):
                # The dark heads and dents remain flush with the cargo plane.
                for row in (.119, .50, .881):
                    if abs(v - row) > .012:
                        continue
                    for nail in (.28, .73):
                        d = ((u - nail) / .054)**2 + ((v - row) / .0065)**2
                        if d < 2.0:
                            shift -= 12 * (2 - d)
                        if d < .6:
                            shift -= 35
            rows.extend(max(0, min(255, round(base + shift))) for base in boards[board])

    def chunk(kind, payload):
        return pack(">I", len(payload)) + kind + payload + pack(">I", crc32(kind + payload))

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", pack(">IIBBBBB", GRAIN_W, GRAIN_H, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", compress(rows, 9))
        + chunk(b"IEND", b"")
    )


class Skid:
    def __init__(self, detailed):
        self.faces = defaultdict(list)
        self.detailed = detailed

    def face(self, group, vertices, tint, uv):
        axis = normal(*vertices[:3])
        self.faces[group].append((vertices, axis, tint, uv))

    def timber(self, center, dimensions, rgb, *, strip=5, bevel=0.0, deck=False):
        x, y, z = center
        w, h, d = (k / 2 for k in dimensions)

        def rim(at, inset):
            return [
                (x - w + inset, at, z - d + inset),
                (x - w + inset, at, z + d - inset),
                (x + w - inset, at, z + d - inset),
                (x + w - inset, at, z - d + inset),
            ]

        group = "wood"
        base_shade = (1.0, 1.0, 1.0, 1.0)
        uv = atlas_strip(strip)
        bottom = rim(y - h, bevel)
        top = rim(y + h, 0.0)
        rings = [bottom, rim(y - h + bevel, 0.0), top] if bevel else [bottom, top]
        top_tint = base_shade if self.detailed else color(rgb, 1.08 if deck else .81)
        bottom_tint = (.55, .55, .55, 1.0) if self.detailed else color(rgb, .56)
        self.face(group, top, top_tint, uv)
        self.face(group, bottom[::-1], bottom_tint, uv[::-1])
        for band, (lower, upper) in enumerate(zip(rings, rings[1:])):
            shade = .73 if bevel and band == 0 else .86
            side_tint = (shade, shade, shade, 1.0) if self.detailed else color(rgb, shade)
            for edge in range(4):
                next_edge = (edge + 1) % 4
                # Side grain follows the long edge of each plank or bearer.
                if dimensions[0] > dimensions[2]:
                    side_uv = uv[::-1] if edge % 2 == 0 else uv
                else:
                    side_uv = uv if edge % 2 == 0 else uv[::-1]
                corners = [lower[edge], lower[next_edge], upper[next_edge], upper[edge]]
                self.face(group, corners, side_tint, side_uv)

    def fastener(self, x, y, z, rotation, radius):
        # Rung repair heads protrude only half a millimetre past their bearer.
        # They remain below cargo height and inside the original deck outline.
        head = [
            (x + radius * cos(rotation + i * pi / 3),
             y + radius * sin(rotation + i * pi / 3), z)
            for i in range(6)
        ]
        for i in range(6):
            corners = [(x, y, z), head[(i + 1) % 6], head[i]]
            tint = color((123, 121, 109), 1.06 if i in (2, 3) else .80)
            self.face("metal", corners, tint, [(0.0, 0.0)] * 3)

    def write(self, path, texture=None):
        out = BinaryModel()
        materials = [dict(name="Weathered hardwood", pbrMetallicRoughness=dict(
            baseColorFactor=[1, 1, 1, 1], roughnessFactor=.90, metallicFactor=0))]
        if self.detailed:
            materials[0]["pbrMetallicRoughness"]["baseColorTexture"] = {"index": 0}
            materials.append(dict(name="Recessed iron repair heads", pbrMetallicRoughness=dict(
                baseColorFactor=[1, 1, 1, 1], roughnessFactor=.62, metallicFactor=.72)))
        primitives = []
        for group, faces in self.faces.items():
            vertices = []
            normals = []
            colors = []
            uvs = []
            indices = []
            for polygon, face_normal, tint, uv in faces:
                start = len(vertices)
                vertices.extend(polygon)
                normals.extend([face_normal] * len(polygon))
                colors.extend([tint] * len(polygon))
                uvs.extend(uv)
                for i in range(1, len(polygon) - 1):
                    indices.extend([(start,), (start + i,), (start + i + 1,)])
            attributes = {
                "POSITION": out.accessor(vertices, "VEC3", "f", 5126, 34962, bounds=True),
                "NORMAL": out.accessor(normals, "VEC3", "f", 5126, 34962),
                "COLOR_0": out.accessor(colors, "VEC4", "f", 5126, 34962),
            }
            if texture and group == "wood":
                attributes["TEXCOORD_0"] = out.accessor(uvs, "VEC2", "f", 5126, 34962)
            primitives.append(dict(
                attributes=attributes,
                material=int(group == "metal"),
                indices=out.accessor(indices, "SCALAR", "H", 5123, 34963),
            ))
        name = path.stem
        scene = {
            "asset": {"version": "2.0", "generator": "Survival Lab original receiving skid"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": name, "mesh": 0}],
            "meshes": [{"name": name, "primitives": primitives}],
            "materials": materials,
            "bufferViews": out.views,
            "accessors": out.accessors,
        }
        if texture:
            scene.update(
                images=[{"name": "Original weathered hardwood grain",
                         "bufferView": out.view(texture), "mimeType": "image/png"}],
                textures=[{"sampler": 0, "source": 0}],
                samplers=[{"magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071}],
            )
        out.write(path, scene)


class BinaryModel:
    def __init__(self):
        self.data = bytearray()
        self.views = []
        self.accessors = []

    def pad(self):
        self.data.extend(bytes((-len(self.data)) % 4))

    def view(self, data, target=None):
        self.pad()
        view = {"buffer": 0, "byteOffset": len(self.data), "byteLength": len(data)}
        if target:
            view["target"] = target
        self.views.append(view)
        self.data.extend(data)
        return len(self.views) - 1

    def accessor(self, rows, shape, code, component, target, *, bounds=False):
        data = b"".join(pack("<" + len(row) * code, *row) for row in rows)
        accessor = dict(bufferView=self.view(data, target), componentType=component,
                        count=len(rows), type=shape)
        if bounds:
            accessor.update(min=[min(axis) for axis in zip(*rows)],
                            max=[max(axis) for axis in zip(*rows)])
        self.accessors.append(accessor)
        return len(self.accessors) - 1

    def write(self, path, scene):
        self.pad()
        scene["buffers"] = [{"byteLength": len(self.data)}]
        header = json.dumps(scene, separators=(",", ":"), allow_nan=False).encode()
        header += b" " * ((-len(header)) % 4)
        json_chunk = pack("<I4s", len(header), b"JSON") + header
        bin_chunk = pack("<I4s", len(self.data), b"BIN\0") + self.data
        magic = pack("<4sII", b"glTF", 2, len(json_chunk) + len(bin_chunk) + 12)
        path.write_bytes(magic + json_chunk + bin_chunk)


def build(detailed):
    model = Skid(detailed)
    for i, x in enumerate(RUNNERS):
        model.timber((x, .0115, 0.0), (.095, .023, .835), TAN, strip=5 + i,
                     bevel=.004 if detailed else 0.0)
    for i, z in enumerate(BEARERS):
        model.timber((0.0, .1085, z), (.718, .025, .095), TAN, strip=5 + i,
                     bevel=.004 if detailed else 0.0)
        for x in RUNNERS:
            model.timber((x, .0595, z), (.093, .073, .130), (135, 103, 65), strip=7,
                         bevel=.003 if detailed else 0.0)
    for i, x in enumerate(CENTRES):
        model.timber((x, (TOP + DECK_BOTTOM) / 2, 0.0),
                     (BOARD_WIDTH, TOP - DECK_BOTTOM, BOARD_LENGTH),
                     BOARD_TONES[i], strip=i, bevel=.004 if detailed else 0.0, deck=True)
    if detailed:
        for x in (-.271, .254):
            for offset in (-.027, .027):
                model.fastener(x + offset, .109, BEARERS[0] - .048, .07 + offset * 5, .0054)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path(__file__).resolve().parents[2] / "assets/kits/models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    build(False).write(args.output / "receiving-skid-base.glb")
    build(True).write(args.output / "receiving-skid-detailed.glb", plank_grain())


if __name__ == "__main__":
    main()
