"""Build the original Prairie Loop shuttle, two-leaf doorway, and transit stops.

Coordinates are metres. The bus origin is its plan centre on grade, front is
-Z, and the curb is +X. The 0.96 m door aperture is centred at Z=-2.45.
Use two copies of the door leaf at X=1.152 and Z=-2.685 / -2.215.
Both stops have a grade origin and face the approaching rider along -Z.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import cos, sin, sqrt, tau
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_grocer166_van import box_clip
from build_retail154_sales import stream
from build_woodworks import axle, profile_box


DOOR_Z = -2.45
DOOR_HALF = 0.48
SILL_Y = 0.34
DOOR_TOP = 2.592
BODY_X = 1.162
END_Z = 3.64
WHEEL_X = 1.005
WHEEL_R = 0.398
AXLES = (-1.48, 2.10)


def front_quad(m, mat, z, x0, x1, y0, y1, *, rear=False):
    face = ((x1, y0, z), (x0, y0, z), (x0, y1, z), (x1, y1, z))
    m.quad(mat, (face[1], face[0], face[3], face[2]) if rear else face)


def side_quad(m, mat, side, z0, z1, low0, low1, high0, high1, x0=BODY_X, x1=BODY_X):
    face = (
        (side * x1, low1, z1), (side * x0, low0, z0),
        (side * x0, high0, z0), (side * x1, high1, z1),
    )
    m.quad(mat, face if side > 0 else (face[1], face[0], face[3], face[2]))


def characters(draw, text, at, size, color, anchor="mm"):
    draw.text(at, text, font=ImageFont.load_default(size=size), fill=color, anchor=anchor,
              stroke_width=int(size > 52), stroke_fill=color)


def graphics(folder):
    ink, cream, teal, amber = (16, 32, 34), (247, 241, 214), (24, 87, 79), (244, 178, 67)
    display = Image.new("RGB", (512, 100), ink)
    pen = ImageDraw.Draw(display)
    for x in range(8, 510, 8):
        for y in range(8, 100, 8):
            pen.point((x, y), fill=(49, 54, 39))
    characters(pen, "PRAIRIE LOOP", (256, 49), 62, amber)
    display.save(folder / "prairie-destination.png")

    livery = Image.new("RGB", (768, 140), teal)
    pen = ImageDraw.Draw(livery)
    pen.rounded_rectangle((3, 3, 764, 136), 16, outline=cream, width=5)
    pen.ellipse((42, 23, 143, 122), fill=cream)
    for inset in (0, 12, 24):
        pen.arc((56+inset, 38+inset, 127+inset, 102+inset), 201, 300, fill=teal, width=7)
    pen.rectangle((165, 20, 171, 121), fill=amber)
    characters(pen, "PRAIRIE LOOP", (456, 49), 56, cream)
    characters(pen, "COMMUNITY SHUTTLE", (456, 105), 28, cream)
    livery.save(folder / "prairie-livery.png")

    flag = Image.new("RGB", (240, 210), teal)
    pen = ImageDraw.Draw(flag)
    pen.rounded_rectangle((4, 4, 235, 206), 14, outline=cream, width=6)
    pen.rounded_rectangle((47, 24, 192, 117), 15, fill=cream)
    for x in (60, 118):
        pen.rounded_rectangle((x, 36, x+54, 81), 5, fill=teal)
        pen.ellipse((x+5, 101, x+28, 128), fill=cream)
    pen.line((62, 91, 177, 91), fill=teal, width=7)
    characters(pen, "BUS STOP", (120, 158), 39, cream)
    pen.line((52, 185, 187, 185), fill=amber, width=7)
    flag.save(folder / "prairie-flag.png")

    schedule = Image.new("RGB", (300, 386), cream)
    pen = ImageDraw.Draw(schedule)
    pen.rectangle((0, 0, 299, 68), fill=teal)
    characters(pen, "PRAIRIE LOOP", (150, 35), 31, cream)
    pen.line([(49, 101), (49, 227), (126, 227), (126, 284)], fill=teal, width=9)
    for (x, y), label in [((49, 108), "PARK"), ((49, 166), "LIBRARY"),
                           ((49, 227), "MARKET"), ((126, 284), "COMMONS")]:
        pen.ellipse((x-10, y-10, x+10, y+10), fill=amber, outline=teal, width=3)
        characters(pen, label, (x+21, y), 19, ink, "lm")
    pen.line((24, 323, 276, 323), fill=teal, width=3)
    characters(pen, "COMMUNITY TRANSIT", (150, 350), 19, teal)
    schedule.save(folder / "prairie-schedule.png")


def glass(m, name, color, opacity):
    material = m.material(name, color, 0.24, 0.10)
    spec = m.materials[material]
    spec["alphaMode"] = "BLEND"
    spec["doubleSided"] = True
    spec["pbrMetallicRoughness"]["baseColorFactor"][3] = opacity
    return material


def coach_materials(m):
    return {
        "paint": m.material("Deep prairie green coach enamel", (0.037, 0.235, 0.204), .42, .23),
        "light": m.material("Warm ivory upper coach enamel", (.76, .72, .58), .52, .13),
        "stripe": m.material("Amber enamel and entry marks", (.86, .48, .11), .48, .10),
        "skirt": m.material("Lower slate impact moulding", (.067, .099, .105), .67, .14),
        "black": m.material("Charcoal seals and fender lips", (.025, .038, .039), .76),
        "rubber": m.material("All-season tire rubber", (.034, .034, .033), .88),
        "hub": m.material("Machined wheel trim", (.43, .46, .43), .38, .72),
        "floor": m.material("Warm non-slip transit flooring", (.155, .135, .100), .80),
        "trim": m.material("Anodized satin silver", (.51, .54, .48), .43, .64),
        "upholstery": m.material("Petrol woven seating", (.069, .169, .165), .89),
        "seat_back": m.material("Warm grey moulded seat shell", (.28, .28, .218), .70),
        "grip": m.material("Safety yellow handrails", (.84, .508, .108), .52, .21),
        "glass": glass(m, "Smoked blue-green vehicle glazing", (.092, .225, .247), .38),
        "windscreen": glass(m, "Clearer front laminated glass", (.145, .237, .270), .30),
        "lamp": m.material("Warm white headlamp lens", (.92, .83, .62), .22, .24),
        "turn": m.material("Amber turn and step lenses", (.85, .31, .039), .29),
        "red": m.material("Ruby tail and brake lenses", (.60, .035, .023), .31),
        "display": m.material("Prairie Loop illuminated destination", (1, 1, 1), .49,
                              base="prairie-destination.png"),
        "livery": m.material("Original Prairie Loop coach livery", (1, 1, 1), .55, .07,
                             base="prairie-livery.png"),
    }


def running_gear(m, mat):
    for z in AXLES:
        for side in (-1, 1):
            x = side * WHEEL_X
            profile = ((-.101, .347), (-.088, .378), (-.071, WHEEL_R),
                       (.071, WHEEL_R), (.088, .378), (.101, .347))
            for (a, ra), (b, rb) in zip(profile, profile[1:]):
                rod(m, mat["rubber"], (x+a, WHEEL_R, z), (x+b, WHEEL_R, z), ra, rb, 28)
            hub = side * 1.109
            axle(m, mat["black"], (hub, WHEEL_R, z), 0, .02, .282)
            axle(m, mat["hub"], (hub + side*.013, WHEEL_R, z), 0, .024, .236)
            axle(m, mat["skirt"], (hub + side*.027, WHEEL_R, z), 0, .025, .187)
            axle(m, mat["hub"], (hub + side*.048, WHEEL_R, z), 0, .022, .081)
            for i in range(6):
                a = i*tau/6
                y, zz = WHEEL_R + .111*sin(a), z + .111*cos(a)
                axle(m, mat["hub"], (hub + side*.043, y, zz), 0, .017, .021, 6)
        axle(m, mat["black"], (0, WHEEL_R, z), 0, 1.88, .052)
    m.box(mat["skirt"], (0, .290, .02), (1.52, .110, 7.22))


def arch(z):
    return max([.375] + [WHEEL_R + sqrt(.455**2 - (z - center)**2)
                         for center in AXLES if abs(z - center) < .455])


def flank(m, mat, side):
    door_left, door_right = DOOR_Z - DOOR_HALF, DOOR_Z + DOOR_HALF
    stations = sorted(set([-END_Z, door_left, door_right, END_Z,
                           *(a + .455*k/12 for a in AXLES for k in range(-12, 13))]))
    for z0, z1 in zip(stations, stations[1:]):
        if side > 0 and door_left <= z0 and z1 <= door_right:
            continue
        low0, low1 = arch(z0), arch(z1)
        band0, band1 = low0+.088, low1+.088
        side_quad(m, mat["skirt"], side, z0, z1, low0, low1, band0, band1, 1.146, 1.146)
        side_quad(m, mat["paint"], side, z0, z1, band0, band1, 1.39, 1.39)
        side_quad(m, mat["stripe"], side, z0, z1, 1.21, 1.21, 1.26, 1.26, 1.164, 1.164)
        if abs((z0+z1)/2 - min(AXLES, key=lambda a: abs(a-(z0+z1)/2))) < .453:
            side_quad(m, mat["black"], side, z0, z1, low0, low1,
                      low0+.036, low1+.036, 1.170, 1.170)

    windows = [(-3.52, -2.98), (-1.89, -.55), (-.43, .86), (.99, 2.28), (2.40, 3.51)]
    if side < 0:
        windows = [(-3.52, -2.37), (-2.24, -.91), (-.79, .54), (.67, 1.98), (2.10, 3.51)]
    boundaries = sorted(set([-END_Z, END_Z, door_left, door_right,
                             *(z for bounds in windows for z in bounds)]))
    for z0, z1 in zip(boundaries, boundaries[1:]):
        if side > 0 and door_left <= z0 and z1 <= door_right:
            side_quad(m, mat["light"], side, z0, z1, DOOR_TOP, DOOR_TOP, 2.77, 2.77)
            continue
        mid = (z0+z1)/2
        if any(a < mid < b for a, b in windows):
            side_quad(m, mat["glass"], side, z0, z1, 1.42, 1.42, 2.55, 2.55, 1.150, 1.150)
            side_quad(m, mat["black"], side, z0, z1, 1.388, 1.388, 1.452, 1.452)
            side_quad(m, mat["black"], side, z0, z1, 2.52, 2.52, 2.58, 2.58)
            side_quad(m, mat["light"], side, z0, z1, 2.58, 2.58, 2.77, 2.77)
        else:
            side_quad(m, mat["light"], side, z0, z1, 1.39, 1.39, 2.77, 2.77)
    for z0, z1 in windows:
        for z in (z0, z1):
            m.box(mat["black"], (side*1.157, 1.99, z), (.025, 1.12, .038))
        if z1-z0 > 1.0:
            side_quad(m, mat["trim"], side, z0+.03, z1-.03, 2.153, 2.153, 2.176, 2.176,
                      1.151, 1.151)

    side_quad(m, mat["livery"], side, -.83, 1.79, .891, .891, 1.235, 1.235, 1.171, 1.171)
    for z in (-3.38, -.04, 3.15):
        m.box(mat["turn"], (side*1.164, .675, z), (.022, .063, .132))
    # Roof gutter and lower protection rail stop at the jamb instead of crossing the opening.
    trim_runs = [(-END_Z, door_left), (door_right, END_Z)] if side > 0 else [(-END_Z, END_Z)]
    for z0, z1 in trim_runs:
        m.box(mat["black"], (side*1.164, 2.742, (z0+z1)/2), (.021, .029, z1-z0))
    if side > 0:
        for z in (door_left-.017, door_right+.017):
            m.box(mat["black"], (1.144, 1.475, z), (.060, 2.270, .034))
        m.box(mat["black"], (1.143, DOOR_TOP+.023, DOOR_Z), (.062, .045, .960))
        m.box(mat["trim"], (.905, SILL_Y-.016, DOOR_Z), (.540, .032, .944))
        m.box(mat["grip"], (1.160, SILL_Y+.004, DOOR_Z), (.027, .008, .929))
        m.box(mat["lamp"], (1.145, 2.665, DOOR_Z), (.035, .041, .225))
    else:
        # A low equipment hatch and horizontal pull identify the opposite flank.
        side_quad(m, mat["skirt"], side, -2.89, -2.07, .497, .497, 1.02, 1.02, 1.167, 1.167)
        m.box(mat["trim"], (side*1.167, .936, -2.38), (.015, .035, .165))
    for y in (.760, .826, .892):
        side_quad(m, mat["skirt"], side, 2.75, 3.41, y, y, y+.025, y+.025, 1.166, 1.166)


def ends(m, mat):
    for direction in (-1, 1):
        z, rim = direction * 3.885, direction * END_Z
        for side in (-1, 1):
            points = (
                (side*BODY_X, .39, rim), (side*.960, .43, z),
                (side*.960, 2.73, z), (side*BODY_X, 2.77, rim),
            )
            m.quad(mat["paint"], points if side*direction < 0 else points[::-1])
        m.box(mat["paint"], (0, .987, direction*3.863), (1.928, .898, .053))
        m.box(mat["skirt"], (0, .417, direction*3.931), (1.955, .205, .138))
        m.box(mat["black"], (0, .470, direction*3.965), (1.912, .053, .038))
        m.box(mat["light"], (0, 2.669, direction*3.822), (1.935, .174, .102))
        for x in (-.857, .857):
            m.box(mat["light"], (x, 1.958, direction*3.847), (.209, 1.218, .081))
        if direction < 0:
            # A shallow rake leaves the lower glass outboard of the dashboard.
            m.quad(mat["windscreen"], ((.756, 1.436, -3.890), (-.756, 1.436, -3.890),
                                      (-.756, 2.570, -3.780), (.756, 2.570, -3.780)))
            m.box(mat["black"], (0, 1.440, -3.880), (1.545, .059, .057))
            m.box(mat["black"], (0, 2.571, -3.787), (1.539, .059, .054))
            for x in (-.37, .37):
                rod(m, mat["black"], (x+.142, 1.462, -3.895), (x-.115, 1.645, -3.884), .013, .009, 7)
                rod(m, mat["black"], (x-.202, 1.634, -3.885), (x+.083, 1.648, -3.884), .010, .010, 7)
        else:
            front_quad(m, mat["glass"], 3.885, -.754, .754, 1.43, 2.568, rear=True)
            m.box(mat["black"], (0, 1.454, 3.886), (1.535, .052, .043))
            m.box(mat["black"], (0, 2.562, 3.887), (1.535, .050, .044))
            m.box(mat["black"], (0, 2.007, 3.891), (.042, 1.075, .032))
        front_quad(m, mat["display"], direction*3.876, -.610, .610, 2.594, 2.739,
                   rear=direction>0)
        for x in (-.664, .664):
            m.box(mat["black"], (x, .873, direction*3.896), (.447, .268, .061))
            m.box(mat["trim"], (x, .914, direction*3.932), (.395, .113, .038))
            m.box(mat["lamp" if direction<0 else "red"],
                  (x, .914, direction*3.956), (.361, .072, .015))
            m.box(mat["turn"], (x, .807, direction*3.948), (.346, .049, .012))
            m.box(mat["red" if direction>0 else "lamp"], (x, .538, direction*3.932),
                  (.130, .038, .020))
        m.box(mat["black"], (0, .867, direction*3.895), (.691, .177, .039))
        for y in (.806, .852, .898, .941):
            m.box(mat["trim"], (0, y, direction*3.924), (.588, .015, .035))
        m.box(mat["light"], (0, .490, direction*3.998), (.287, .104, .004))
    # Close-in mirrors are inside the body envelope shown by the driving fit.
    for side in (-1, 1):
        rod(m, mat["black"], (side*.931, 2.176, -3.893),
            (side*1.087, 2.205, -3.781), .028, .026, 10)
        round_corners(m, mat["black"], (side*1.105, 2.221, -3.756), (.130, .285, .087), .034)
        m.box(mat["trim"], (side*1.107, 2.22, -3.708), (.086, .226, .008))
    # The cap lamps are easily separated from the destination glass in silhouette.
    for x in (-.75, 0., .75):
        m.box(mat["turn"], (x, 2.746, -3.808), (.085, .034, .027))
    for x in (-.71, .71):
        m.box(mat["red"], (x, 2.754, 3.804), (.111, .040, .024))


def roof(m, mat):
    stations = [(-3.89, .951, 2.725, 2.814), (-3.63, 1.162, 2.77, 2.880),
                (3.63, 1.162, 2.77, 2.880), (3.89, .950, 2.725, 2.814)]
    sections = [
        [(-x, e, z), (-x+.145, h-.030, z), (-x+.33, h, z),
         (x-.33, h, z), (x-.145, h-.030, z), (x, e, z)]
        for z, x, e, h in stations
    ]
    for a, b in zip(sections, sections[1:]):
        for k in range(len(a)-1):
            m.quad(mat["light"], (a[k], b[k], b[k+1], a[k+1]))
    # A low central HVAC pod carries two dark vents and light seam caps.
    round_corners(m, mat["skirt"], (0, 2.909, .19), (1.091, .085, 2.21), .029)
    round_corners(m, mat["light"], (0, 2.967, .19), (1.014, .104, 2.08), .039)
    for z in (-.424, .822):
        m.box(mat["skirt"], (0, 3.012, z), (.638, .012, .383))
        for x in (-.27, -.18, -.09, 0., .09, .18, .27):
            m.box(mat["trim"], (x, 3.017, z), (.029, .006, .322))
    for x in (-.752, .752):
        m.box(mat["trim"], (x, 2.885, .108), (.029, .020, 6.148))


def saloon(m, mat):
    # A lower yellow-nosed entrance step joins the raised passenger deck.
    door0, door1 = DOOR_Z-DOOR_HALF, DOOR_Z+DOOR_HALF
    for z0, z1 in [(-3.69, door0), (door1, 3.67)]:
        m.box(mat["floor"], (0, .506, (z0+z1)/2), (2.116, .065, z1-z0))
    m.box(mat["floor"], (-.269, .506, DOOR_Z), (1.578, .065, .958))
    for n in range(7):
        z = DOOR_Z-.393+n*.131
        m.box(mat["black"], (.918, SILL_Y+.001, z), (.356, .002, .019))
    m.box(mat["black"], (0, .543, .727), (.610, .008, 5.553))
    for x in (-.309, .309):
        m.box(mat["grip"], (x, .551, .726), (.014, .005, 5.545))
    for x in (-.551, .551):
        for z in (-.86, 1.46, 3.27):
            rod(m, mat["grip"], (x, .535, z), (x, 2.666, z), .025, .025, 9)
        rod(m, mat["grip"], (x, 2.496, -1.64), (x, 2.496, 3.32), .026, .026, 10)
        for z in (-.271, .613, 1.776, 2.611):
            rod(m, mat["trim"], (x, 2.493, z), (x, 2.294, z), .010, .010, 7)
            m.box(mat["grip"], (x, 2.285, z), (.068, .038, .035))
    for z in (-1.07, -.16, .78, 1.73, 2.66):
        for side in (-1, 1):
            x = side*.730
            m.box(mat["trim"], (x, .635, z), (.089, .187, .183))
            round_corners(m, mat["seat_back"], (x, .780, z), (.683, .155, .460), .050)
            round_corners(m, mat["upholstery"], (x, .824, z-.029), (.646, .104, .408), .044)
            round_corners(m, mat["seat_back"], (x, 1.091, z+.176), (.682, .598, .125), .054)
            round_corners(m, mat["upholstery"], (x, 1.090, z+.109), (.631, .528, .071), .032)
            m.box(mat["skirt"], (side*.398, 1.000, z+.055), (.048, .035, .204))
    round_corners(m, mat["skirt"], (0, 1.086, -3.484), (1.875, .258, .384), .066)
    round_corners(m, mat["upholstery"], (-.594, .844, -2.987), (.473, .148, .455), .064)
    round_corners(m, mat["seat_back"], (-.594, 1.174, -2.776), (.476, .724, .154), .056)
    rod(m, mat["black"], (-.613, 1.037, -3.453), (-.613, 1.231, -3.258), .031, .026, 10)
    for i in range(16):
        def point(j):
            a = j*tau/16
            return (-.613 + .174*cos(a), 1.236 + .159*sin(a), -3.269 - .067*sin(a))
        rod(m, mat["black"], point(i), point(i+1), .017, .017, 7)
    m.box(mat["trim"], (.435, .685, -2.875), (.130, .292, .123))
    m.box(mat["grip"], (.459, .875, -2.882), (.156, .113, .148))


def shuttle(folder):
    m = Model("transit172-shuttle", folder)
    mat = coach_materials(m)
    for key, rgb in [("lamp", (.19, .15, .09)), ("red", (.085, .004, .001)),
                     ("display", (.33, .24, .085))]:
        m.materials[mat[key]]["emissiveFactor"] = list(rgb)
        if key == "display":
            m.materials[mat[key]]["emissiveTexture"] = m.materials[mat[key]][
                "pbrMetallicRoughness"]["baseColorTexture"]
    running_gear(m, mat)
    for side in (-1, 1):
        flank(m, mat, side)
    ends(m, mat)
    roof(m, mat)
    saloon(m, mat)
    return m


def door(folder):
    m = Model("transit172-shuttle-door", folder)
    teal = m.material("Prairie green lower door panel", (.037, .235, .204), .42, .23)
    amber = m.material("Amber door livery", (.86, .48, .11), .48, .10)
    frame = m.material("Graphite powder-coated door extrusion", (.033, .047, .047), .59, .28)
    gasket = m.material("Flexible rubber door seals", (.020, .027, .028), .88)
    metal = m.material("Stainless door runner pins", (.52, .56, .51), .37, .67)
    pane = glass(m, "Tinted safety glazing", (.11, .226, .245), .36)
    m.box(teal, (0, .705, 0), (.043, .680, .420))
    for z in (-.214, .214):
        m.box(frame, (0, 1.475, z), (.045, 2.231, .033))
    m.box(frame, (0, 2.572, 0), (.045, .043, .451))
    m.box(gasket, (0, .385, 0), (.045, .046, .445))
    m.box(frame, (0, 1.052, 0), (.045, .047, .442))
    side_quad(m, pane, 1, -.201, .201, 1.066, 1.066, 2.557, 2.557, .013, .013)
    for z in (-.219, .219):
        m.box(gasket, (0, 1.858, z), (.022, 1.373, .017))
    m.box(amber, (.019, 1.230, 0), (.008, .060, .414))
    m.box(metal, (-.025, 1.160, 0), (.013, .041, .163))
    for z in (-.108, .108):
        axle(m, metal, (0, 2.587, z), 1, .016, .021, 9)
    return m


def stop_materials(m):
    return {
        "steel": m.material("Deep green powder-coated steel", (.045, .207, .180), .52, .40),
        "trim": m.material("Pale anodized metal trim", (.56, .61, .52), .42, .64),
        "shadow": m.material("Charcoal glazing gaskets", (.032, .048, .045), .77),
        "shoe": m.material("Warm fibre cement plinths", (.42, .409, .356), .83),
    }


def shelter(folder):
    m = Model("transit172-shelter", folder)
    mat = stop_materials(m)
    mat.update({
        "roof": m.material("Warm light roof enamel", (.69, .67, .54), .56, .21),
        "wood": m.material("Honey-brown sealed seat battens", (.49, .287, .134), .60),
        "glass": glass(m, "Clear shelter safety glazing", (.255, .502, .477), .19),
        "etch": m.material("Pale etched safety bars", (.67, .76, .68), .77),
        "schedule": m.material("Prairie Loop route card", (1, 1, 1), .62, base="prairie-schedule.png"),
    })
    for x in (-1.337, 1.337):
        for z in (-.434, .455):
            m.box(mat["shoe"], (x, .030, z), (.205, .060, .213))
            m.box(mat["shadow"], (x, .070, z), (.160, .023, .168))
            m.box(mat["steel"], (x, 1.253, z), (.091, 2.381, .104))
            for dx in (-.064, .064):
                for dz in (-.064, .064):
                    axle(m, mat["trim"], (x+dx, .086, z+dz), 1, .014, .013, 6)
        m.box(mat["steel"], (x, .287, .011), (.083, .320, .892))
        m.box(mat["trim"], (x, .451, .022), (.097, .036, .828))
        m.box(mat["steel"], (x, 2.313, .020), (.091, .067, .901))
        side = 1 if x > 0 else -1
        side_quad(m, mat["glass"], side, -.383, .402, .466, .466, 2.277, 2.277,
                  1.327, 1.327)
        for y in (1.221, 1.268):
            side_quad(m, mat["etch"], side, -.38, .40, y, y, y+.021, y+.021,
                      1.331, 1.331)
    for x0, x1 in [(-1.283, -.445), (-.411, .411), (.445, 1.283)]:
        front_quad(m, mat["glass"], .460, x0, x1, .469, 2.301)
        for y in (1.221, 1.268):
            front_quad(m, mat["etch"], .451, x0+.004, x1-.004, y, y+.021)
    for x in (-.430, .430):
        m.box(mat["steel"], (x, 1.375, .457), (.054, 1.900, .047))
    for y in (.257, .437, 2.309):
        m.box(mat["steel"], (0, y, .459), (2.635, .090 if y>.42 else .331, .063))
    # The roof falls to the street-side lip. Folded seams and gutter set the scale.
    profile_box(m, mat["roof"], (-1.449, 1.449),
                [(2.443,-.616),(2.489,.605),(2.556,.605),(2.512,-.616)])
    m.box(mat["steel"], (0, 2.458, -.596), (2.896, .112, .044))
    m.box(mat["trim"], (0, 2.508, -.615), (2.888, .018, .010))
    for x in (-1.121, -.560, 0., .560, 1.121):
        profile_box(m, mat["trim"], (x-.013,x+.013),
                    [(2.509,-.602),(2.554,.595),(2.569,.595),(2.524,-.602)])
    for x in (-.911, 1.095):
        m.box(mat["trim"], (x, 2.341, -.135), (.122, .041, .236))
    rod(m, mat["trim"], (1.383, 2.427, .490), (1.383, .229, .490), .021, .021)
    m.box(mat["shadow"], (1.384, .228, .470), (.053, .078, .086))

    for x in (-.565, .359, 1.031):
        m.box(mat["steel"], (x, .237, .159), (.063, .474, .094))
        m.box(mat["steel"], (x, .406, .176), (.061, .066, .398))
        m.box(mat["steel"], (x, .651, .334), (.057, .417, .057))
    for z in (-.013, .074, .161, .248):
        m.box(mat["wood"], (.240, .468, z), (1.817, .064, .075))
    for y in (.691, .789, .887):
        m.box(mat["wood"], (.240, y, .335), (1.817, .079, .050))
    for x in (-.579, .335, 1.045):
        rod(m, mat["steel"], (x, .509, .007), (x, .660, .007), .022, .022, 9)
        rod(m, mat["steel"], (x, .659, .007), (x, .659, .304), .023, .023, 9)

    m.box(mat["steel"], (-.926, 1.598, .411), (.474, .588, .050))
    front_quad(m, mat["schedule"], .384, -1.143, -.709, 1.324, 1.870)
    return m


def pole(folder):
    m = Model("transit172-stop-pole", folder)
    mat = stop_materials(m)
    flag = m.material("Original Prairie Loop stop flag", (1, 1, 1), .46, base="prairie-flag.png")
    m.box(mat["shoe"], (0, .034, 0), (.180, .068, .180))
    m.box(mat["shadow"], (0, .076, 0), (.153, .016, .153))
    for x in (-.057, .057):
        for z in (-.057, .057):
            axle(m, mat["trim"], (x, .090, z), 1, .013, .012, 6)
    axle(m, mat["steel"], (0, 1.192, 0), 1, 2.211, .034, 16)
    axle(m, mat["trim"], (0, .277, 0), 1, .021, .037, 16)
    m.box(mat["steel"], (0, 2.385, -.022), (.437, .425, .060))
    m.box(mat["trim"], (0, 2.386, -.055), (.412, .396, .011))
    front_quad(m, flag, -.061, -.199, .199, 2.193, 2.576)
    front_quad(m, flag, .009, -.199, .199, 2.193, 2.576, rear=True)
    for y in (2.284, 2.473):
        m.box(mat["trim"], (0, y, .015), (.143, .041, .021))
    return m


def metadata(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Loop transit builder"
    if not doc["images"]:
        for key in ("images", "textures", "samplers"):
            del doc[key]


def audit(path):
    data = path.read_bytes()
    assert unpack_from("<4sII", data) == (b"glTF", 2, len(data))
    n, kind = unpack_from("<I4s", data, 12)
    assert kind == b"JSON"
    doc = json.loads(data[20:20+n])
    payload = data[28+n:]
    images = doc.get("images", [])
    assert all("uri" not in i for i in images)
    points, tris = [], []
    for primitive in doc["meshes"][0]["primitives"]:
        vertices = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
        indices = [i for (i,) in stream(doc, payload, primitive["indices"], "<H")]
        points.extend(vertices)
        tris.extend([vertices[i] for i in indices[k:k+3]] for k in range(0, len(indices), 3))
    axes = list(zip(*points))
    lo, hi = [min(a) for a in axes], [max(a) for a in axes]
    envelopes = {"transit172-shuttle": (1.175, 3.021, 4.0),
                 "transit172-shuttle-door": (.034, 2.600, .231),
                 "transit172-shelter": (1.450, 2.600, .620),
                 "transit172-stop-pole": (.220, 2.600, .090)}
    x, h, z = envelopes[path.stem]
    tolerance = .00003
    assert -tolerance <= lo[1] <= (.38 if path.stem.endswith("-door") else tolerance)
    assert hi[1] <= h+tolerance and max(hi[0], -lo[0]) <= x+tolerance, (path.name, lo, hi)
    assert max(hi[2], -lo[2]) <= z+tolerance, (path.name, lo, hi)
    assert 1 <= len(tris) <= 13000
    if path.stem == "transit172-shuttle":
        aperture = ((0, .573, 1.19), (1, SILL_Y+.018, DOOR_TOP-.023),
                    (2, DOOR_Z-DOOR_HALF+.021, DOOR_Z+DOOR_HALF-.021))
        assert not any(box_clip(tri, aperture) for tri in tris), "Static mesh in the passenger door"
    if path.stem == "transit172-shuttle-door":
        assert hi[0] + 1.152 <= 1.175 + tolerance
    if path.stem == "transit172-shelter":
        approach = ((0, -1.23, 1.23), (1, .055, 2.15), (2, -.62, -.10))
        assert not any(box_clip(tri, approach) for tri in tris), "Furniture or frame blocks the shelter opening"
    return {
        "bounds_min_m": [round(v, 6) for v in lo], "bounds_max_m": [round(v, 6) for v in hi],
        "triangles": len(tris), "embedded_images": len(images),
        "sha256": sha256(data).hexdigest(),
    }


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path, help="Write an optional geometry and SHA-256 receipt.")
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    receipt = {}
    with TemporaryDirectory(prefix="transit172-") as temp:
        folder = Path(temp)
        graphics(folder)
        for build in (shuttle, door, shelter, pole):
            model = build(folder)
            model.write(args.output, configure_scene=metadata)
            path = args.output / f"{model.name}.glb"
            receipt[path.name] = audit(path)
    if args.audit:
        args.audit.parent.mkdir(exist_ok=True, parents=True)
        args.audit.write_text(json.dumps(receipt, indent=2)+"\n", encoding="utf-8")


if __name__ == "__main__":
    main()
