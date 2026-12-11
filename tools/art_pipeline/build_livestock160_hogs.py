"""Build original domestic hog coats and floor-origin posture scenes.

Front faces local -Z. Scene0 is standing, 1/2 walking, 3 feeding, 4 resting,
and 5 drinking. The simulation can select scene handles without an animation
graph. All six scenes share embedded coat textures and material definitions.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT, cross, subtract, unit
from build_gallery_fittings import rod
from build_workshop157_bench import mapped


BODY = (
    (-.457, .524, .049, .079), (-.403, .543, .127, .148),
    (-.333, .548, .202, .207), (-.232, .534, .244, .247),
    (-.111, .530, .264, .253), (.018, .533, .272, .253),
    (.162, .540, .272, .250), (.300, .553, .259, .238),
    (.429, .553, .228, .218), (.515, .553, .181, .184),
    (.577, .549, .117, .131), (.609, .553, .051, .073),
    (.626, .555, .006, .013),
)
# Head relative to the shoulder joint, with flattened snout and distinct jowls.
HEAD = (
    (-.441, -.134, .089, .058), (-.409, -.127, .116, .070),
    (-.365, -.116, .104, .072), (-.309, -.103, .107, .083),
    (-.256, -.077, .127, .116), (-.204, -.049, .153, .149),
    (-.138, -.019, .170, .169), (-.055, .008, .160, .169),
    (.022, .004, .145, .139), (.071, -.008, .073, .100),
    (.092, -.011, .009, .019),
)
POSES = ("Stand", "Walk A", "Walk B", "Feed", "Rest", "Drink")


def shade(a, b, mix):
    return tuple(x + (y - x) * mix for x, y in zip(a, b, strict=True))


def smooth(lo, hi, value):
    t = min(1., max(0., (value - lo) / (hi - lo)))
    return t * t * (3 - 2 * t)


def textures(folder, coat):
    size = 192, 128
    pigmented = Image.new("RGB", size)
    normal = Image.new("RGB", size)
    response = Image.new("RGB", size)
    rng = Random(160120)
    for y in range(size[1]):
        length = y / (size[1] - 1)
        for x in range(size[0]):
            theta = tau * x / size[0]
            belly = .5 - .5 * sin(theta)
            pale = shade((192, 130, 122), (227, 173, 156), belly)
            if coat == "belt":
                dark = shade((63, 57, 53), (111, 86, 75), belly)
                edge = .021 * sin(theta * 3) + .009 * cos(theta * 7)
                band = smooth(.13, .18, length + edge) * (1 - smooth(.47, .53, length + edge))
                pale = shade(dark, shade((195, 169, 151), (232, 188, 166), belly), band)
            dander = 2.9 * sin(x * .56 + cos(y * .71)) + 2.5 * cos(x * .29 - y * .7)
            mottle = 3.6 * sin(theta * 9 + sin(y * .09)) * cos(theta * 4 - y * .21)
            gain = dander + mottle + rng.uniform(-1.8, 1.8)
            pigmented.putpixel((x, y), tuple(round(c + gain) for c in pale))
            normal.putpixel((x, y), (round(128 + dander * .77), round(128 + mottle * .56), 255))
            response.putpixel((x, y), (255, round(174 + dander * 1.2), 0))
    pigmented.save(folder / "hog-coat-base.jpg", quality=94, subsampling=0)
    normal.save(folder / "hog-coat-normal.png", compress_level=9)
    response.save(folder / "hog-coat-arm.png", compress_level=9)


def shift(p, y):
    return p[0], p[1] + y, p[2]


def turn_x(p, radians):
    x, y, z = p
    return x, y * cos(radians) - z * sin(radians), y * sin(radians) + z * cos(radians)


def identity(p):
    return p


def loft(m, material, rings, axis, project=identity, segments=16):
    """Smooth radial rings. Each row holds its axis, centre and two radii."""
    grid = []
    for along, u, v, ru, rv in rings:
        row = []
        for i in range(segments):
            theta = tau * i / segments
            a, b = u + ru * cos(theta), v + rv * sin(theta)
            p = (a, b, along) if axis == 2 else (b, along, a)
            row.append(project(p))
        grid.append(row)

    def vertex(row, segment):
        r, i = grid[row], segment % segments
        point = r[i]
        u = unit(subtract(r[(i + 1) % segments], r[(i - 1) % segments]))
        ray = subtract(grid[min(row + 1, len(grid) - 1)][i], grid[max(0, row - 1)][i])
        n = unit(cross(u, ray))
        return point, n, (*u, 1.), (segment / segments, row / (len(grid) - 1))

    for j in range(len(grid) - 1):
        for i in range(segments):
            m.faces[material].append([vertex(j, i), vertex(j, i + 1),
                                      vertex(j + 1, i + 1), vertex(j + 1, i)])
    for ring, reverse in ((0, True), (len(grid) - 1, False)):
        row = grid[ring]
        hub = tuple(sum(p[i] for p in row) / segments for i in range(3))
        for i in range(0, segments, 2):
            edge = [row[(i + j) % segments] for j in range(3)]
            m.quad(material, [hub, *(reversed(edge) if reverse else edge)])


def features(m, palette, state, level):
    _, cheek, ear, nose, nostril, _, eye, tag, _ = palette
    angle = {"Feed": -.49, "Drink": -.26, "Rest": -.08,
             "Walk A": .035, "Walk B": -.025}.get(state, 0.)
    pivot = .541 + level

    def project(p):
        x, y, z = turn_x(p, angle)
        return x + (.046 if state == "Rest" else 0.), y + pivot, z - .340

    def head_rings(sections):
        return [(z, 0., y, rx, ry) for z, y, rx, ry in sections]

    loft(m, cheek, head_rings(HEAD), 2, project)
    lip = ((-.465, -.132, .078, .040), (-.461, -.132, .105, .055),
           (-.448, -.132, .122, .066), (-.429, -.132, .117, .064),
           (-.415, -.132, .100, .060))
    loft(m, nose, head_rings(lip), 2, project)
    for side in (-1, 1):
        mark = [(-.469, side * .048, -.124, .011, .008),
                (-.465, side * .051, -.124, .025, .013),
                (-.460, side * .052, -.124, .020, .012)]
        loft(m, nostril, mark, 2, project, 8)

        def eye_area(p):
            x, y, z = p
            return project((x + side * .143, y + .040, z - .184))

        loft(m, nose, [(-.031, .0, -.002, .011, .012),
                       (-.014, .0, 0., .026, .019),
                       (.019, .0, .003, .027, .022), (.032, .0, .002, .007, .012)],
             2, eye_area, 10)
        loft(m, eye, [(-.018, side * .017, .001, .010, .010),
                      (-.005, side * .022, .002, .011, .013),
                      (.014, side * .016, .004, .007, .012)],
             2, eye_area, 8)

        def ear_project(p):
            x, y, z = p
            return project((side * x, y, z))

        # The far edge folds toward the snout at the narrowing tip.
        pinna = ((.093, -.112, .096, .041, .051),
                 (.156, -.121, .127, .043, .083),
                 (.216, -.158, .153, .027, .075),
                 (.267, -.198, .174, .018, .054),
                 (.304, -.209, .196, .012, .029),
                 (.326, -.210, .204, .006, .005))
        # Reflect the whole contour while preserving winding on the left.
        if side < 0:
            pinna = [(y, z, x, rz, -rx) for y, z, x, rz, rx in pinna]
        loft(m, cheek, pinna, 1, ear_project, 12)
        cupped = ((.159, -.154, .130, .013, .057),
                  (.210, -.180, .155, .011, .056),
                  (.255, -.216, .177, .008, .039),
                  (.292, -.220, .197, .007, .012))
        if side < 0:
            cupped = [(y, z, x, rz, -rx) for y, z, x, rz, rx in cupped]
        loft(m, ear, cupped, 1, ear_project, 10)
        if side > 0:
            # Ear tag is sized for the gameplay zoom and sits toward the base.
            a = project((.207, .168, -.140))
            b = project((.207, .109, -.143))
            rod(m, tag, a, b, .024, .020, 8)


def legs(m, palette, coat, state, level):
    skin, cheek, _, _, _, hoof, _, _, pale_front = palette
    for side in (-1, 1):
        for hind in (False, True):
            shoulder = .171 if hind else .164
            z0 = .380 if hind else -.254
            offset, lift = 0., 0.
            hip_y = (.568 if hind else .491) + level
            knee_x = shoulder + .015
            foot_x = shoulder + .018
            if state in ("Walk A", "Walk B"):
                phase = side * (1 if hind else -1) * (1 if state == "Walk A" else -1)
                offset = phase * .115
                lift = .062 if phase < 0 else 0.
            if state == "Rest":
                knee_x += .104
                foot_x += .122
                offset = -.135 if hind else .128
            foot_z = z0 + offset - (.022 if hind else .025)
            knee_z = z0 + offset * .62 + (.073 if hind else -.019)
            knee_y = .086 if state == "Rest" else .185 + lift * .66
            hock_y = .043 if state == "Rest" else .094 + lift
            size = .113 if hind else .093
            material = (cheek if hind else pale_front) if coat == "belt" else skin
            profile = [
                (.032 + lift, foot_z, side * foot_x, .048, .042),
                (hock_y, foot_z + .023, side * foot_x, .053, .044),
                (knee_y, knee_z, side * knee_x, .071 if hind else .057, .060),
                ((knee_y + hip_y) * .54, z0 + offset * .25, side * shoulder, size * 1.1, size),
                (hip_y, z0, side * shoulder, size * .95, size * .83),
            ]
            loft(m, material, profile, 1, segments=12)
            # Two separated toes and a low centrally recessed heel.
            for split in (-.023, .023):
                x = side * foot_x + split
                z = foot_z - .019
                toe = [(lift, z, x, .048, .020), (.021 + lift, z, x, .052, .022),
                       (.051 + lift, z + .014, x, .038, .019)]
                loft(m, hoof, toe, 1, segments=8)
            m.box(hoof, (side * foot_x, .029 + lift, foot_z + .015), (.091, .045, .045))


def tail(m, pigment, level, state):
    points = [(.002, .665, .522), (.014, .680, .611), (.029, .712, .649)]
    curl_sign = -.9 if state == "Rest" else 1.
    for i in range(13):
        theta = pi * 1.7 * i / 12
        r = .052 - .022 * i / 12
        points.append((.060 + r * sin(theta) * curl_sign,
                       .745 - r * cos(theta), .670 + .048 * i / 12))
    for i, (a, b) in enumerate(pairwise(points)):
        r = .018 - .009 * i / (len(points) - 1)
        rod(m, pigment, shift(a, level), shift(b, level), r, r - .0006, 8)


def geometry(m, palette, coat, state):
    level = {"Walk A": .007, "Walk B": .002, "Rest": -.250}.get(state, 0.)
    body = [(z, 0., y, rx, ry) for z, y, rx, ry in BODY]
    loft(m, palette[0], body, 2, lambda p: shift(p, level), 24)
    legs(m, palette, coat, state, level)
    features(m, palette, state, level)
    tail(m, palette[1], level, state)


def primitives(model, faces):
    result = []
    for mat, quads in faces.items():
        vertices = list(dict.fromkeys(vertex for face in quads for vertex in face))
        index = {v: i for i, v in enumerate(vertices)}
        material = model.materials[mat]
        attributes = {"POSITION": model.accessor([v[0] for v in vertices], "VEC3", "f", 5126, 34962, bounds=True),
                      "NORMAL": model.accessor([v[1] for v in vertices], "VEC3", "f", 5126, 34962)}
        if "normalTexture" in material:
            attributes["TANGENT"] = model.accessor([v[2] for v in vertices], "VEC4", "f", 5126, 34962)
        if "baseColorTexture" in material["pbrMetallicRoughness"]:
            attributes["TEXCOORD_0"] = model.accessor([v[3] for v in vertices], "VEC2", "f", 5126, 34962)
        indices = [(index[face[i]],) for face in quads for i in (0, 1, 2, 0, 2, 3)]
        result.append({"attributes": attributes, "material": mat,
                       "indices": model.accessor(indices, "SCALAR", "H", 5123, 34963)})
    return result


def hog(coat, folder, output):
    textures(folder, coat)
    model = Model(f"livestock160-hog-{coat}", folder)
    pink = coat == "rose"
    palette = (
        mapped(model, "Dappled swine coat", "hog-coat", metallic=0.),
        model.material("Head, ears and tail", (.60, .337, .291) if pink else (.096, .072, .061), .73),
        model.material("Ear interior", (.61, .246, .227) if pink else (.273, .145, .122), .72),
        model.material("Muzzle and eyelid", (.48, .220, .198) if pink else (.174, .095, .083), .72),
        model.material("Nostrils", (.080, .038, .034), .78),
        model.material("Cloven hooves", (.134, .091, .077) if pink else (.078, .062, .056), .74),
        model.material("Brown eyes", (.037, .022, .018), .33),
        model.material("Herd tag", (.68, .423, .110) if pink else (.226, .486, .389), .56),
        model.material("Pale front legs", (.63, .445, .345), .75),
    )

    def configure(document):
        document["asset"]["generator"] = "Survival Lab livestock posture builder"
        document["scenes"] = []
        document["nodes"] = []
        document["meshes"] = []
        for index, state in enumerate(POSES):
            model.faces.clear()
            geometry(model, palette, coat, state)
            mesh = primitives(model, model.faces)
            document["meshes"].append({"name": state, "primitives": mesh})
            document["nodes"].append({"mesh": index, "name": state})
            document["scenes"].append({"name": state, "nodes": [index]})
        document["buffers"][0]["byteLength"] = len(model.binary)

    model.write(output, configure_scene=configure)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="livestock-hog-coats-") as tmp:
        folder = Path(tmp)
        for coat in ("rose", "belt"):
            hog(coat, folder, output)


if __name__ == "__main__":
    main()
