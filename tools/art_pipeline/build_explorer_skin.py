"""Build the original field surveyor in metres, facing +Z with +Y up."""

import argparse
import json
import math
import struct
from pathlib import Path


# The bind pivots are shared with the in-game movement and contact poses.
BONES = [
    ("Body", None, (0, 0, 0)),
    ("Head", 0, (0, 1.264, 0)),
    ("Shoulder.L", 0, (-.204, 1.201, 0)),
    ("Elbow.L", 2, (-.204, .954, 0)),
    ("Hip.L", 0, (-.095, .735, 0)),
    ("Knee.L", 4, (-.095, .390, 0)),
    ("Ankle.L", 5, (-.095, .135, 0)),
    ("Shoulder.R", 0, (.204, 1.201, 0)),
    ("Elbow.R", 7, (.204, .954, 0)),
    ("Hip.R", 0, (.095, .735, 0)),
    ("Knee.R", 9, (.095, .390, 0)),
    ("Ankle.R", 10, (.095, .135, 0)),
]

CANVAS = (186, 101, 52)
WAXED = (114, 71, 49)
LINING = (61, 80, 69)
DENIM = (68, 85, 88)
PACK = (89, 108, 83)
WEB = (70, 70, 48)
METAL = (176, 164, 128)
LEATHER = (80, 65, 54)
SOLE = (48, 47, 43)
SKIN = (178, 123, 90)
HAIR = (62, 49, 42)
CAP = (149, 149, 112)


def linear(channel):
    channel = min(255, max(0, channel)) / 255
    return channel / 12.92 if channel <= .04045 else ((channel + .055) / 1.055) ** 2.4


def rigidity(joint):
    return lambda _position: ((joint, 1.0),)


def ramp(value, low, high):
    t = min(1., max(0., (value - low) / (high - low)))
    return t * t * (3. - 2. * t)


class Sculpt:
    def __init__(self):
        self.positions = []
        self.colors = []
        self.joints = []
        self.weights = []
        self.faces = []

    def vertex(self, position, color, skin, gain=0):
        self.positions.append(position)
        self.colors.append(tuple(linear(c + gain) for c in color) + (1.,))
        bind = [(bone, w) for bone, w in skin(position) if w > 1.e-7]
        assert 0 < len(bind) <= 4 and all(0 <= bone < len(BONES) for bone, _ in bind)
        total = sum(w for _, w in bind)
        self.joints.append(tuple(bone for bone, _ in bind) + (0,) * (4 - len(bind)))
        self.weights.append(tuple(w / total for _, w in bind) + (0.,) * (4 - len(bind)))
        return len(self.positions) - 1

    def loaf(self, x, z, rows, color, skin, *, count=16, folds=0., color_at=None):
        """Loft tailored cross-sections. A row gives height, half-width, half-depth, and forward offset."""
        rings = []
        for y, width, depth, shift in rows:
            ring = []
            for i in range(count):
                angle = math.tau * i / count
                weave = math.sin(3 * angle + y * 33) + .43 * math.sin(7 * angle - y * 19)
                radius = 1. + folds * weave
                nx, nz = math.sin(angle), math.cos(angle)
                point = (x + nx * width * radius, y, z + shift + nz * depth * radius)
                base = color if color_at is None else color_at(y, nx, nz)
                broad = 3.0 * nz + 2.0 * nx + (5. * weave if folds else 0.)
                ring.append(self.vertex(point, base, skin, broad))
            rings.append(ring)
        self.cap(rings[0], rows[0], x, z, color, skin, top=False)
        for lower, upper in zip(rings, rings[1:]):
            for i in range(count):
                j = (i + 1) % count
                self.faces.extend(((lower[i], lower[j], upper[j]), (lower[i], upper[j], upper[i])))
        self.cap(rings[-1], rows[-1], x, z, color, skin, top=True)

    def cap(self, outer, row, x, z, color, skin, *, top):
        center = self.vertex((x, row[0], z + row[3]), color, skin)
        for i, current in enumerate(outer):
            following = outer[(i + 1) % len(outer)]
            self.faces.append((center, current, following) if top else (center, following, current))

    def tape(self, path, half_width, color, skin, *, rear=False):
        """A surface-bound strip with a narrow raised centre, following a signed seam."""
        rings = []
        sign = -1. if rear else 1.
        for x, y, z in path:
            rings.append([
                self.vertex((x - half_width, y, z), color, skin, -8),
                self.vertex((x, y, z + sign * .004), color, skin, 7),
                self.vertex((x + half_width, y, z), color, skin, -5),
            ])
        for a, b in zip(rings, rings[1:]):
            for i in range(2):
                for face in ((a[i], a[i + 1], b[i + 1]), (a[i], b[i + 1], b[i])):
                    self.faces.append(face[::-1] if rear else face)

    def normals(self):
        normals = [[0., 0., 0.] for _ in self.positions]
        for face in self.faces:
            a, b, c = (self.positions[i] for i in face)
            u, v = ([p - q for p, q in zip(point, a)] for point in (b, c))
            n = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
            assert sum(k * k for k in n) > 1.e-20
            for index in face:
                for channel in range(3):
                    normals[index][channel] += n[channel]
        return [tuple(c / math.hypot(*n) for c in n) for n in normals]


def body(s):
    torso = rigidity(0)
    s.loaf(0, 0, [
        (.69, .149, .104, -.009), (.747, .167, .113, -.009), (.854, .163, .114, 0),
    ], DENIM, torso, folds=.022)

    def panels(y, x, z):
        if y > 1.154 + .03 * z or abs(x) > .91 and y < 1.10:
            return WAXED
        return CANVAS

    s.loaf(0, 0, [
        (.765, .166, .116, -.002), (.796, .188, .137, 0), (.834, .182, .131, .005),
        (.874, .178, .135, .002), (.918, .172, .120, .006), (.978, .169, .124, .009),
        (1.030, .180, .121, .009), (1.081, .183, .135, .01), (1.144, .193, .133, .010),
        (1.200, .207, .122, .006), (1.242, .192, .111, .002), (1.268, .105, .089, 0),
    ], CANVAS, torso, folds=.035, color_at=panels)
    s.loaf(0, 0, [
        (1.223, .110, .098, 0), (1.263, .113, .101, 0), (1.292, .088, .083, -.006),
    ], LINING, torso)
    front = [(0, .802, .149), (.006, .86, .149), (-.002, .961, .143),
             (.003, 1.08, .154), (0, 1.18, .143), (0, 1.252, .112)]
    s.tape(front, .010, WAXED, torso)
    s.tape([(x+.004, y, z+.007) for x, y, z in front], .0028, METAL, torso)
    s.loaf(.006, .145, [(1.124, .006, .004, 0), (1.145, .008, .006, 0)], METAL, torso, count=8)
    for side in (-1, 1):
        x = side * .111
        # Bellows and flap sit on the wrapped front panel of the jacket.
        s.loaf(x, .092, [
            (.837, .033, .020, 0), (.847, .044, .039, .006), (.910, .049, .040, .010),
            (.933, .047, .035, .009),
        ], (160, 85, 45), torso, count=12, folds=.03)
        s.loaf(x, .108, [
            (.915, .045, .027, .008), (.940, .048, .031, .008), (.954, .043, .023, .008),
        ], (202, 121, 62), torso, count=12)
        s.loaf(x, .148, [(.926, .006, .002, 0), (.934, .006, .003, 0)], METAL, torso, count=8)
        strap = [(side*.120, .889, .106), (side*.142, .982, .104),
                 (side*.133, 1.085, .119), (side*.122, 1.177, .113),
                 (side*.109, 1.234, .105), (side*.093, 1.252, .085)]
        s.tape(strap, .015, WEB, torso)
        s.loaf(side*.134, .125, [(1.029, .015, .006, 0), (1.059, .015, .008, 0)],
               (143, 138, 105), torso, count=12)
    s.loaf(0, -.147, [
        (.883, .089, .043, 0), (.913, .120, .067, -.015), (.986, .130, .081, -.024),
        (1.108, .126, .079, -.023), (1.167, .111, .070, -.011), (1.191, .082, .043, -.002),
    ], PACK, torso, folds=.035)
    s.loaf(0, -.222, [
        (1.060, .106, .027, 0), (1.087, .128, .043, -.003),
        (1.147, .127, .040, 0), (1.171, .099, .032, .014),
    ], (117, 127, 91), torso)
    for side in (-1, 1):
        s.tape([(side*.071,.928,-.227), (side*.080,1.005,-.255),
                (side*.080,1.080,-.267), (side*.076,1.139,-.264)],
               .011, WEB, torso, rear=True)
    s.loaf(-.127, -.168, [
        (.940, .020, .023, 0), (.960, .027, .026, 0), (1.075, .027, .026, .005),
        (1.092, .017, .016, .005), (1.108, .014, .014, .005),
    ], (151, 150, 108), torso, count=12)


def head(s):
    skull = rigidity(1)
    s.loaf(0, .005, [(1.254,.050,.053,0), (1.301,.056,.057,0), (1.337,.063,.060,.007)],
           SKIN, skull)
    s.loaf(0, 0, [
        (1.298,.036,.042,.043), (1.311,.055,.060,.031), (1.338,.073,.076,.025),
        (1.363,.084,.085,.017), (1.393,.090,.091,.010), (1.426,.091,.086,.008),
        (1.453,.084,.083,.001), (1.481,.066,.063,-.004),
    ], SKIN, skull, count=20,
       color_at=lambda y, _x, z: (142, 105, 83) if y < 1.34 and z > 0 else SKIN)
    s.loaf(0, -.067, [
        (1.334,.065,.022,0), (1.373,.087,.035,.001), (1.429,.089,.038,0),
        (1.453,.068,.037,.005),
    ], HAIR, skull)
    s.loaf(0, .100, [
        (1.357,.010,.008,0), (1.372,.021,.021,.006), (1.390,.017,.027,-.001),
        (1.417,.012,.014,-.010),
    ], (186, 128, 93), skull, count=12)
    for side in (-1, 1):
        s.loaf(side*.088, .009, [
            (1.344,.010,.013,0), (1.365,.016,.021,0), (1.388,.015,.018,0),
            (1.399,.008,.011,0),
        ], (160, 106, 79), skull, count=12)
        s.tape([(side*.041, 1.397, .099), (side*.041, 1.404, .098)], .016,
               (95, 70, 56), skull)
        s.tape([(side*.038, 1.416, .097), (side*.043, 1.422, .095)], .016, HAIR, skull)
    s.tape([(-.001,1.335,.103), (0,1.341,.105)], .024, (113, 75, 62), skull)
    s.loaf(0, -.002, [
        (1.426,.090,.094,.003), (1.443,.104,.111,.003), (1.470,.103,.108,-.001),
        (1.498,.087,.089,-.005), (1.519,.058,.068,-.008), (1.527,.022,.032,-.008),
    ], CAP, skull, count=20, folds=.016,
       color_at=lambda y, _x, _z: (96, 102, 83) if y <= 1.443 else CAP)
    s.loaf(0, .084, [
        (1.427,.089,.063,.012), (1.436,.104,.083,.012), (1.446,.101,.075,.007),
    ], (111, 117, 88), skull, count=16)
    s.tape([(0,1.455,.111), (0,1.466,.108), (0,1.488,.093)], .020, (180, 171, 132), skull)


def limbs(s, sign, first):
    shoulder, elbow, hip, knee, ankle = range(first, first + 5)
    x = sign * .204

    def arm(point):
        y = point[1]
        top = ramp(y, 1.149, 1.247)
        distal = 1. - ramp(y, .901, 1.016)
        inside = ramp(sign * (x - point[0]), -.030, .065)
        torso = top * (.70 + .26 * inside)
        return ((0, torso), (shoulder, 1. - torso - distal), (elbow, distal))

    s.loaf(x, 0, [
        (.732,.042,.046,.014), (.753,.046,.054,.008), (.783,.052,.055,.009),
        (.833,.059,.059,.005), (.891,.059,.066,0), (.921,.060,.066,.004),
        (.950,.059,.057,.005), (.981,.063,.069,.003), (1.039,.066,.065,.003),
        (1.095,.072,.071,0), (1.151,.073,.077,0), (1.193,.079,.084,0),
        (1.225,.064,.067,-.003), (1.249,.043,.052,-.004),
    ], CANVAS, arm, folds=.047,
       color_at=lambda y, _x, z: WAXED if y < .767 or y > 1.140 or (.896 < y < .979 and z < -.64) else CANVAS)
    s.loaf(x, .015, [
        (.650,.020,.024,.017), (.670,.032,.036,.014), (.696,.033,.038,.005),
        (.723,.028,.031,0), (.742,.027,.027,0),
    ], SKIN, rigidity(elbow), count=14)
    s.loaf(x - sign*.026, .042, [
        (.681,.009,.013,0), (.700,.013,.017,0), (.718,.010,.014,0),
    ], (172,116,84), rigidity(elbow), count=10)

    x = sign * .095

    def leg(point):
        y = point[1]
        pelvis = ramp(y, .674, .779) * .89
        calf = 1. - ramp(y, .337, .458)
        foot = 1. - ramp(y, .095, .192)
        return ((0, pelvis), (hip, 1. - pelvis - calf), (knee, calf * (1. - foot)), (ankle, calf * foot))

    s.loaf(x, 0, [
        (.137,.052,.058,.003), (.170,.054,.061,.001), (.197,.060,.063,-.005),
        (.249,.065,.072,-.010), (.311,.063,.071,-.005), (.343,.065,.069,.002),
        (.372,.062,.072,.009), (.391,.066,.078,.009), (.416,.069,.073,.005),
        (.465,.071,.082,-.004), (.535,.079,.092,-.008), (.603,.083,.090,0),
        (.680,.089,.098,.002), (.735,.088,.095,0), (.774,.075,.080,-.006),
    ], DENIM, leg, folds=.048,
       color_at=lambda y, nx, nz: (85, 99, 102) if nz > .66 and .365 < y < .42
       else (55, 71, 74) if sign * nx > .94 else DENIM)
    s.tape([(x + sign*.011,.458,.082), (x + sign*.013,.497,.088),
            (x + sign*.012,.545,.093), (x + sign*.010,.578,.093)], .025, (63,80,84), leg)
    s.loaf(x, 0, [
        (0,.067,.109,.033), (.010,.074,.130,.047), (.027,.074,.131,.046),
        (.035,.071,.127,.044),
    ], SOLE, rigidity(ankle), count=16)
    s.loaf(x, 0, [
        (.028,.070,.125,.044), (.045,.071,.130,.046), (.064,.065,.119,.043),
        (.082,.062,.101,.027), (.104,.058,.084,.009), (.137,.057,.075,0),
        (.164,.053,.066,-.001),
    ], LEATHER, leg, color_at=lambda y,x,z: (98,81,65) if y<.084 and z>.64 else LEATHER)
    s.tape([(x,.070,.151), (x,.082,.133), (x,.108,.094), (x,.144,.077)],
           .020, (55, 52, 47), leg)
    for y,z in [(.083,.135), (.096,.112), (.109,.097), (.121,.084)]:
        s.tape([(x,y-.003,z+.003), (x,y+.003,z+.002)], .021, (145,129,99), leg)


def glb(s):
    data = bytearray()
    views, accessors = [], []

    def add(rows, fmt, kind, component, bounds=False):
        payload = b"".join(struct.pack("<" + fmt, *row) for row in rows)
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(payload)})
        data.extend(payload)
        data.extend(bytes((-len(data)) % 4))
        acc = {"bufferView": len(views)-1, "componentType": component, "count": len(rows), "type": kind}
        if bounds:
            acc.update(min=[min(v) for v in zip(*rows)], max=[max(v) for v in zip(*rows)])
        accessors.append(acc)
        return len(accessors)-1

    attrs = {
        "POSITION": add(s.positions, "3f", "VEC3", 5126, bounds=True),
        "NORMAL": add(s.normals(), "3f", "VEC3", 5126),
        "COLOR_0": add(s.colors, "4f", "VEC4", 5126),
        "JOINTS_0": add(s.joints, "4H", "VEC4", 5123),
        "WEIGHTS_0": add(s.weights, "4f", "VEC4", 5126),
    }
    index = add([(i,) for tri in s.faces for i in tri], "H", "SCALAR", 5123)
    matrices = [(1,0,0,0, 0,1,0,0, 0,0,1,0, -x,-y,-z,1) for _,_,(x,y,z) in BONES]
    inverse = add(matrices, "16f", "MAT4", 5126)
    nodes = []
    for i, (name, parent, pivot) in enumerate(BONES):
        origin = (0, 0, 0) if parent is None else BONES[parent][2]
        node = {"name": name, "translation": [round(a-b, 6) for a,b in zip(pivot, origin)]}
        children = [j for j, (_, p, _) in enumerate(BONES) if p == i]
        if children:
            node["children"] = children
        nodes.append(node)
    nodes.append({"name": "Canvased surveyor", "mesh": 0, "skin": 0})
    doc = {
        "asset": {"version": "2.0", "generator": "Survival Lab explorer skin"},
        "scene": 0, "scenes": [{"nodes": [0, len(BONES)]}], "nodes": nodes,
        "meshes": [{"name": "Field surveyor", "primitives": [
            {"attributes": attrs, "indices": index, "material": 0, "mode": 4}
        ]}],
        "skins": [{"name": "Surveyor bind", "joints": list(range(len(BONES))),
                   "skeleton": 0, "inverseBindMatrices": inverse}],
        "materials": [{"name": "Field wardrobe", "pbrMetallicRoughness": {
            "baseColorFactor": [1,1,1,1], "metallicFactor": 0.0, "roughnessFactor": 0.87
        }}],
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(data)}],
    }
    info = json.dumps(doc, separators=(",", ":"), ensure_ascii=True).encode()
    info += b" " * ((-len(info)) % 4)
    total = 12 + 8 + len(info) + 8 + len(data)
    return (struct.pack("<4sII", b"glTF", 2, total) + struct.pack("<I4s", len(info), b"JSON")
            + info + struct.pack("<I4s", len(data), b"BIN\0") + data)


def main():
    default = Path(__file__).resolve().parents[2] / "assets/kits/models/explorer-skinned.glb"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=default)
    options = parser.parse_args()

    s = Sculpt()
    body(s)
    head(s)
    for sign, first in [(-1, 2), (1, 7)]:
        limbs(s, sign, first)
    assert len(s.positions) < 65536
    assert min(y for _,y,_ in s.positions) == 0.
    assert max(y for _,y,_ in s.positions) == 1.527
    assert all(abs(sum(w) - 1) < 1.e-6 for w in s.weights)
    assert {joint for joints, weights in zip(s.joints, s.weights)
            for joint, weight in zip(joints, weights) if weight} == set(range(len(BONES)))
    options.output.write_bytes(glb(s))
    print(f"{options.output}: {len(s.positions):,} vertices, {len(s.faces):,} triangles, {len(BONES)} joints")


if __name__ == "__main__":
    main()
