"""Author an original period ambulance for a 3 x 5 m parked-vehicle reservation.

The origin is grade at the parking centre, +Y is up and +Z is forward.
All lenses are static surface geometry. Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_emergency84_ambulance.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin, sqrt, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_focal_furniture import perimeter


NAME = "emergency84-ambulance"
COACH_SIDE = (-2.26, .50, .474, 2.420)


def faded_finish(size, base, rng, strength=1.0):
    image = Image.new("RGB", size)
    pixels = image.load()
    for y in range(image.height):
        for x in range(image.width):
            sweep = 3 * sin(y / 44 - x / 187) + 3 * sin(x / 53 + sin(y / 21))
            score = (sweep + rng.randrange(-3, 4)) * strength
            pixels[x, y] = tuple(max(0, min(255, round(v + score))) for v in base)
    return image


def label(draw, xy, text, size, color, **kwargs):
    draw.text(xy, text, font=ImageFont.load_default(size=size), fill=color,
              anchor="mm", **kwargs)


def textures(folder):
    rng = Random(198484)
    cream = (213, 204, 175)
    blue = (42, 73, 107)
    red = (152, 54, 42)
    pale = (234, 221, 180)
    paint = faded_finish((384, 256), cream, rng)
    side = faded_finish((1024, 608), cream, rng)
    rear = faded_finish((640, 604), cream, rng)
    for face, size in ((side, (1024, 608)), (rear, (640, 604))):
        draw = ImageDraw.Draw(face)
        width, height = size
        upper = round(height * .62)
        draw.rectangle((0, upper, width, upper + 42), fill=blue)
        draw.rectangle((0, upper + 45, width, upper + 57), fill=red)
        draw.line((0, upper + 1, width, upper + 1), fill=(159, 177, 179), width=1)
        draw.line((0, upper + 58, width, upper + 58), fill=(190, 163, 135), width=1)
        # Wash and road grit accumulate below the band and around the panel edge.
        for _ in range(340):
            x = rng.randrange(4, width - 4)
            y = rng.randrange(upper + 58, height - 3)
            if rng.randrange(height - upper) > y - upper:
                continue
            base = face.getpixel((x, y))
            draw.line((x, y, x + 1, y + rng.randrange(1, 7)),
                      fill=tuple(max(0, v - rng.randrange(2, 11)) for v in base))
        for _ in range(145):
            x = rng.randrange(4, width - 5)
            y = rng.randrange(12, height - 9)
            if x > 20 and x < width - 22 and not upper < y < upper + 60:
                continue
            base = face.getpixel((x, y))
            draw.point((x, y), fill=tuple(min(255, v + 13) for v in base))
    draw = ImageDraw.Draw(side)
    draw.ellipse((122, 205, 236, 319), fill=blue)
    draw.arc((130, 213, 228, 311), 0, 359, fill=pale, width=3)
    draw.line([(142, 261), (158, 261), (170, 243), (183, 279), (198, 252),
               (207, 261), (216, 261)], width=6, fill=pale, joint="curve")
    label(draw, (578, 252), "AMBULANCE", 99, blue, stroke_width=1)
    label(draw, (576, 326), "COUNTY MEDICAL TRANSPORT", 32, blue)
    draw.line((286, 300, 864, 300), fill=(112, 132, 141), width=2)

    draw = ImageDraw.Draw(rear)
    label(draw, (320, 45), "AMBULANCE", 47, blue, stroke_width=1)
    draw.rounded_rectangle((261, 489, 379, 567), radius=6, fill=blue)
    label(draw, (320, 528), "08", 51, pale)

    glass = faded_finish((256, 208), (37, 57, 65), rng, .45)
    draw = ImageDraw.Draw(glass)
    for y in range(208):
        glare = 1.0 - y / 208
        shade = (round(38 + 35 * glare), round(53 + 35 * glare), round(60 + 39 * glare))
        draw.line((0, y, 255, y), fill=shade)
    draw.polygon([(0, 37), (256, 0), (256, 12), (0, 72)], fill=(79, 100, 108))
    draw.polygon([(0, 79), (256, 26), (256, 31), (0, 87)], fill=(84, 101, 107))

    tire = faded_finish((384, 112), (43, 44, 39), rng, .33)
    draw = ImageDraw.Draw(tire)
    for x in range(-12, 403, 19):
        for row in (0, 1):
            y = row * 55
            draw.line((x + row * 9, y, x + 11 + row * 9, y + 50),
                      fill=(25, 27, 24), width=3)
    for y in (27, 54, 79):
        draw.line((0, y, 383, y), fill=(28, 29, 25), width=2)
    lens = faded_finish((208, 84), (205, 202, 174), rng, .35)
    draw = ImageDraw.Draw(lens)
    for x in range(6, 208, 9):
        draw.line((x, 1, x, 83), fill=(177, 179, 167), width=2)
    for y in (21, 58):
        draw.line((1, y, 207, y), fill=(211, 200, 179), width=3)
    plate = Image.new("RGB", (192, 90), (197, 190, 147))
    draw = ImageDraw.Draw(plate)
    draw.rounded_rectangle((3, 3, 188, 86), radius=6, outline=blue, width=4)
    label(draw, (96, 42), "EMS 08", 40, blue)
    for name, image in [("cream", paint), ("side", side), ("rear", rear), ("glass", glass),
                        ("tire", tire), ("lens", lens), ("plate", plate)]:
        image.save(folder / f"{name}.jpg", quality=92, subsampling=0)


def materials(m):
    specs = [
        ("cream", "Aged warm cream coach enamel", (1, 1, 1), .45, .13, "cream"),
        ("livery", "County transport coach panel", (1, 1, 1), .48, .11, "side"),
        ("rear", "County transport painted rear panel", (1, 1, 1), .50, .11, "rear"),
        ("glass", "Tinted cab and privacy glazing", (1, 1, 1), .26, .12, "glass"),
        ("rubber", "Door seals and bumper rubber", (.086, .086, .072), .84, .0, None),
        ("tread", "Weathered tire and tread", (1, 1, 1), .87, .0, "tire"),
        ("chassis", "Charcoal underbody and grille", (.124, .135, .13), .78, .12, None),
        ("metal", "Brushed silver transfer hardware", (.53, .55, .51), .46, .61, None),
        ("steel", "Pressed wheel steel and cab trim", (.36, .42, .40), .57, .48, None),
        ("lens", "Fluted clear headlamp", (1, 1, 1), .34, .05, "lens"),
        ("red", "Weathered red marker lens", (.64, .126, .088), .28, .0, None),
        ("amber", "Moulded amber corner marker lens", (.79, .40, .101), .40, .0, None),
        ("blue", "Muted cobalt trim", (.145, .23, .35), .51, .16, None),
        ("plate", "County fleet registration", (1, 1, 1), .64, .0, "plate"),
    ]
    return {key: m.material(label_, rgb, roughness, metal, base=None if image is None else image + ".jpg")
            for key, label_, rgb, roughness, metal, image in specs}


def end_face(m, mat, x0, x1, y0, y1, z, uv=(0, 0, 1, 1)):
    if z < 0:
        x0, x1 = x1, x0
    m.quad(mat, [(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], uv)


def side_face(m, mat, sign, x, z0, z1, low0, low1, high0, high1, atlas=None):
    corners = [(x, low0, z0), (x, low1, z1), (x, high1, z1), (x, high0, z0)]
    if sign > 0:
        corners = [corners[index] for index in (1, 0, 3, 2)]
    m.quad(mat, corners)
    if atlas is not None:
        start, end, bottom, top = atlas
        face = m.faces[mat][-1]
        m.faces[mat][-1] = [
            (point, normal, tangent, (
                (point[2] - start) / (end - start) if sign < 0 else (end - point[2]) / (end - start),
                (top - point[1]) / (top - bottom)))
            for point, normal, tangent, _ in face
        ]


def arch_panels(m, material, sign, x, start, stop, wheel_z, base, top, atlas=None):
    """Leave the wheel well open and follow its outline with the skins."""
    wheel_y = .365
    half = .410
    stations = [(start, base)]
    for i in range(17):
        angle = pi - pi * i / 16
        stations.append((wheel_z + half * cos(angle), max(base, wheel_y + half * sin(angle))))
    stations.append((stop, base))
    for (z0, y0), (z1, y1) in pairwise(stations):
        side_face(m, material, sign, x, z0, z1, y0, y1, top, top, atlas)
    return stations[1:-1]


def arch_edge(m, mat, sign, x, curve):
    for (z0, y0), (z1, y1) in pairwise(curve):
        if y0 <= .49 and y1 <= .49:
            continue
        side_face(m, mat, sign, x, z0, z1, y0, y1, y0 + .035, y1 + .035)


def round_end(m, mat, x, y, z, width, height, corner, *, inset_scale=1):
    """Round a fitted panel in its own outward-facing end plane."""
    ring = [(x + u * inset_scale, y + v * inset_scale, z)
            for u, v in perimeter(width, height, corner)]
    for i in range(0, len(ring), 2):
        edge = [ring[(i + j) % len(ring)] for j in range(3)]
        if z < 0:
            edge.reverse()
        points = [(x, y, z), *edge]
        m.quad(mat, points)
        m.faces[mat][-1] = [
            (p, n, t, (.5 + (p[0] - x) / width * (1 if z > 0 else -1), .5 - (p[1] - y) / height))
            for p, n, t, _ in m.faces[mat][-1]
        ]


def wheels(m, mat):
    for sign in (-1, 1):
        for z in (-1.413, 1.390):
            wheel(m, mat, sign, z)


def wheel(m, mat, sign, z):
    count = 28
    y = .365
    tire_rows = [
        (.716, .238, "rubber"), (.719, .307, "rubber"),
        (.750, .354, "rubber"), (.769, .365, "tread"),
        (.919, .365, "tread"), (.951, .346, "rubber"),
        (.962, .307, "rubber"), (.957, .236, "rubber"),
    ]
    def rim(x, radius):
        return [(x * sign, y + radius * cos(tau * i / count), z + radius * sin(tau * i / count))
                for i in range(count)]

    def stack(profiles):
        for (x, r, _), (xx, rr, material) in pairwise(profiles):
            a, b = rim(x, r), rim(xx, rr)
            for i in range(count):
                j = (i + 1) % count
                vertices = [a[i], a[j], b[j], b[i]]
                if sign < 0:
                    vertices.reverse()
                m.quad(mat[material], vertices, (i / count, 0, (i + 1) / count, 1))

    stack(tire_rows)
    stack([(.958, .236, "steel"), (.965, .205, "steel"),
           (.959, .174, "chassis"), (.966, .112, "steel"), (.978, .098, "metal")])
    hub = rim(.978, .098)
    for i in range(0, count, 2):
        points = [(sign * .979, y, z), hub[i], hub[i + 1], hub[(i + 2) % count]]
        m.quad(mat["steel"], points if sign > 0 else points[::-1])
    for i in range(5):
        angle = tau * i / 5
        m.box(mat["metal"], (sign * .982, y + .061 * cos(angle), z + .061 * sin(angle)),
              (.009, .022, .022))
def coach_roof(m, mat):
    profile = [(-.995, 2.388), (-.978, 2.469), (-.923, 2.538), (-.813, 2.568),
               (-.649, 2.579), (.649, 2.579), (.813, 2.568), (.923, 2.538),
               (.978, 2.469), (.995, 2.388)]
    rows = [
        (z, [(x * spread, y - fall, z) for x, y in profile])
        for z, spread, fall in [(-2.263, .982, .048), (-2.169, 1., .0),
                                (.383, 1., .0), (.515, .984, .066)]
    ]
    for (_, a), (_, b) in pairwise(rows):
        for i in range(len(a) - 1):
            m.quad(mat["cream"], [a[i], b[i], b[i + 1], a[i + 1]])
    for end, forward in ((rows[0], False), (rows[-1], True)):
        z, row = end
        for a, b in pairwise(row):
            points = [(a[0], min(2.352, a[1] - .011), z),
                      (b[0], min(2.352, b[1] - .011), z), b, a]
            m.quad(mat["cream"], points if forward else points[::-1])


def coach(m, mat):
    for sign in (-1, 1):
        x = sign * .995
        arch = arch_panels(m, mat["livery"], sign, x, -2.260, .497, -1.413, .474, 2.420, COACH_SIDE)
        arch_edge(m, mat["steel"], sign, sign * 1.001, arch)
        side_face(m, mat["rubber"], sign, sign * 1.003, -2.213, .473, .893, .893, .920, .920)
        # Front crew access and a smaller high patient viewing pane.
        side_face(m, mat["rubber"], sign, sign * 1.001, -.514, .250, 1.879, 1.879, 2.252, 2.252)
        side_face(m, mat["glass"], sign, sign * 1.007, -.486, .222, 1.913, 1.913, 2.223, 2.223)
        for z in (-.558, .278):
            side_face(m, mat["steel"], sign, sign * .998, z - .006, z + .006, .524, .524, 2.312, 2.312)
        m.box(mat["metal"], (sign * 1.003, 1.393, .212), (.020, .038, .144))
        m.box(mat["rubber"], (sign * 1.013, 1.393, .212), (.012, .017, .090))
        for z in (-2.145, .389):
            m.box(mat["amber"], (sign * .998, 2.298, z), (.016, .049, .082))
        m.box(mat["metal"], (sign * .983, .518, .101), (.068, .035, .580))
    m.box(mat["chassis"], (0, .544, -.954), (1.715, .181, 2.721))
    round_end(m, mat["rear"], 0, 1.439, -2.266, 1.981, 1.872, .074)
    round_end(m, mat["cream"], 0, 1.486, .506, 1.965, 1.840, .070)
    coach_roof(m, mat)


def rear_access(m, mat):
    # Door stops and recesses wrap around both patient transfer leaves.
    end_face(m, mat["rubber"], -.010, .010, .564, 2.174, -2.271)
    for x in (-.825, .825):
        end_face(m, mat["steel"], x - .012, x + .012, .594, 2.194, -2.273)
        for y in (.807, 1.898):
            m.box(mat["steel"], (x, y, -2.281), (.101, .045, .032))
            m.box(mat["metal"], (x, y + .003, -2.299), (.058, .026, .011))
    end_face(m, mat["steel"], -.814, .814, .578, .590, -2.273)
    end_face(m, mat["metal"], -.824, .824, 2.181, 2.192, -2.273)
    for x in (-.411, .411):
        round_end(m, mat["rubber"], x, 1.834, -2.272, .640, .462, .064)
        round_end(m, mat["glass"], x, 1.834, -2.277, .589, .412, .056)
        m.box(mat["metal"], (x, 1.628, -2.273), (.538, .012, .012))
    m.box(mat["rubber"], (.092, 1.383, -2.276), (.087, .136, .024))
    m.box(mat["metal"], (.095, 1.393, -2.296), (.025, .101, .035))
    for x in (-.936, .936):
        m.box(mat["rubber"], (x, .827, -2.275), (.097, .355, .029))
        for y, lens in [(.946, "red"), (.825, "amber"), (.708, "lens")]:
            m.box(mat[lens], (x, y, -2.291), (.076, .102, .019))
        m.box(mat["red"], (x, 2.277, -2.273), (.075, .064, .024))
    m.box(mat["metal"], (0, .458, -2.338), (1.879, .134, .120))
    m.box(mat["rubber"], (0, .476, -2.368), (1.741, .091, .064))
    m.box(mat["metal"], (0, .522, -2.341), (.934, .033, .109))
    for x in (-.382, -.251, -.126, 0, .126, .251, .382):
        m.box(mat["rubber"], (x, .541, -2.343), (.092, .007, .089))
    m.box(mat["rubber"], (.644, .650, -2.284), (.276, .130, .018))
    end_face(m, mat["plate"], .516, .772, .591, .709, -2.295)


def cab_window(m, mat, sign):
    def panel(material, profile, extra=0.0):
        points = [(sign * (x + extra), y, z) for z, y, x in profile]
        m.quad(mat[material], points if sign < 0 else points[::-1])
    panel("cream", [(.500, 1.340, .935), (1.569, 1.359, .935),
                    (1.214, 2.108, .842), (.500, 2.108, .842)])
    panel("rubber", [(.560, 1.421, .931), (1.489, 1.421, .931),
                     (1.193, 2.069, .849), (.560, 2.069, .849)], .006)
    panel("glass", [(.584, 1.452, .929), (1.440, 1.452, .929),
                    (1.169, 2.037, .854), (.584, 2.037, .854)], .013)
    panel("steel", [(.721, 1.443, .931), (.747, 1.443, .931),
                    (.747, 2.051, .852), (.721, 2.051, .852)], .014)
    side_face(m, mat["steel"], sign, sign * .939, .530, .543, .619, .619, 1.392, 1.392)
    m.box(mat["rubber"], (sign * .945, 1.341, .673), (.017, .038, .178))
    m.box(mat["metal"], (sign * .961, 1.341, .673), (.020, .020, .139))
    m.box(mat["steel"], (sign * .959, 1.581, 1.386), (.074, .035, .061))
    m.box(mat["rubber"], (sign * 1.009, 1.620, 1.375), (.072, .142, .061))
    # Recessed reflective face on the cabward side of each mirror.
    m.box(mat["metal"], (sign * 1.008, 1.620, 1.341), (.056, .113, .009))


def windscreen(m, mat):
    def glass_panel(material, xl, xr, yl, yh, zb, zh, spread=.93):
        m.quad(mat[material], [(xl, yl, zb), (xr, yl, zb), (xr * spread, yh, zh), (xl * spread, yh, zh)])
    glass_panel("cream", -.934, .934, 1.340, 2.118, 1.585, 1.193, .90)
    glass_panel("rubber", -.858, .858, 1.424, 2.086, 1.549, 1.214, .92)
    for xl, xr in [(-.810, -.020), (.020, .810)]:
        glass_panel("glass", xl, xr, 1.456, 2.061, 1.540, 1.233, .93)
    glass_panel("steel", -.022, .022, 1.425, 2.085, 1.554, 1.220)
    for x in (-.432, .421):
        m.quad(mat["rubber"], [(x - .258, 1.497, 1.531), (x + .218, 1.567, 1.496),
                              (x + .218, 1.588, 1.485), (x - .258, 1.513, 1.529)])


def cab(m, mat):
    for sign in (-1, 1):
        arch = arch_panels(m, mat["cream"], sign, sign * .934, .494, 2.228, 1.390, .474, 1.212)
        arch_edge(m, mat["steel"], sign, sign * .944, arch)
        side_face(m, mat["cream"], sign, sign * .934, .497, 1.560, 1.212, 1.212, 1.374, 1.389)
        side_face(m, mat["cream"], sign, sign * .934, 1.560, 2.235, 1.212, 1.212, 1.393, 1.244)
        side_face(m, mat["blue"], sign, sign * .937, .504, 2.207, 1.081, 1.081, 1.212, 1.212)
        side_face(m, mat["red"], sign, sign * .938, .504, 2.165, 1.025, 1.025, 1.063, 1.063)
        cab_window(m, mat, sign)
        m.box(mat["amber"], (sign * .941, .933, 2.084), (.017, .083, .153))

    m.box(mat["chassis"], (0, .541, 1.396), (1.708, .165, 1.648))
    m.box(mat["cream"], (0, 2.121, .852), (1.689, .067, .715))
    # The bonnet's bevel is visible from the high gameplay camera.
    hood = [(1.550, 1.406), (1.668, 1.383), (2.116, 1.285), (2.236, 1.247)]
    for (z0, y0), (z1, y1) in pairwise(hood):
        m.quad(mat["cream"], [(-.934, y0 - .013, z0), (-.934, y1 - .013, z1),
                              (.934, y1 - .013, z1), (.934, y0 - .013, z0)])
        for x in (-.692, .692):
            m.quad(mat["metal"], [(x - .006, y0 - .012, z0), (x - .006, y1 - .012, z1),
                                  (x + .006, y1 - .012, z1), (x + .006, y0 - .012, z0)])
    windscreen(m, mat)
    m.box(mat["rubber"], (0, 1.395, 1.595), (1.278, .015, .072))
    for x in (-.324, .325):
        for z in (1.563, 1.588, 1.610):
            m.box(mat["steel"], (x, 1.402, z), (.490, .010, .013))


def nose(m, mat):
    round_end(m, mat["cream"], 0, .876, 2.232, 1.867, .760, .058)
    m.box(mat["rubber"], (0, 1.027, 2.239), (1.752, .299, .040))
    m.box(mat["chassis"], (0, 1.052, 2.262), (.864, .224, .023))
    for y in (.961, .998, 1.034, 1.071, 1.109, 1.146):
        m.box(mat["steel"], (0, y, 2.276), (.836, .014, .016))
    for x in (-.256, .262):
        m.box(mat["metal"], (x, 1.052, 2.279), (.013, .221, .013))
    for x in (-.638, .638):
        m.box(mat["metal"], (x, 1.048, 2.267), (.341, .221, .026))
        end_face(m, mat["lens"], x - .151, x + .151, .954, 1.145, 2.282)
        m.box(mat["rubber"], (x, .845, 2.250), (.266, .092, .033))
        m.box(mat["amber"], (x, .846, 2.269), (.226, .069, .018))
    m.box(mat["metal"], (0, .548, 2.283), (1.888, .139, .132))
    m.box(mat["rubber"], (0, .574, 2.338), (1.751, .057, .024))
    m.box(mat["rubber"], (0, .678, 2.258), (.303, .141, .026))
    end_face(m, mat["plate"], -.134, .134, .617, .740, 2.273)


def beacon(m, mat):
    m.box(mat["chassis"], (0, 2.577, .183), (1.338, .031, .237))
    for x in (-.385, .385):
        m.box(mat["metal"], (x, 2.591, .180), (.630, .035, .235))
        m.box(mat["red"], (x, 2.639, .180), (.593, .067, .208))
        for z in (.070, .290):
            m.box(mat["rubber"], (x, 2.615, z), (.609, .016, .012))
            m.box(mat["red"], (x, 2.652, z), (.558, .030, .009))
    m.box(mat["lens"], (0, 2.625, .180), (.146, .047, .213))


def build(folder):
    model = Model(NAME, folder)
    mat = materials(model)
    wheels(model, mat)
    coach(model, mat)
    rear_access(model, mat)
    cab(model, mat)
    nose(model, mat)
    beacon(model, mat)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="emergency84-") as temporary:
        folder = Path(temporary)
        textures(folder)
        build(folder).write(args.output)


if __name__ == "__main__":
    main()
