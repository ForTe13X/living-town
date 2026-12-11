"""Build the original Prairie Loop double-ended railcar and its moving parts.

Dimensions are metres. X spans the track, Y is up, and Z runs along the line.
The car origin is at the center of the plan on the railhead. Place four
copies of railleaf at X=±1.251, Y=0, Z=±.342. Move each .68 m away from
the center to open. The operator faces -Z; rotate the operator around Y by
half a turn when the +Z cab leads. The roof shares the body origin.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
from random import Random
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_grocer166_van import box_clip
from build_retail154_sales import stream
from build_transit172 import front_quad, glass, side_quad
from build_transit173 import label, route_mark
from build_woodworks import axle


SIDE_X = 1.246
END_Z = 7.39
SILL_Y = .62
DOOR_TOP = 2.63
DOOR_HALF = .68
LEAF_HALF = .334
STEEL = (188, 196, 194)


def artwork(folder):
    rng = Random(174)
    steel = Image.new("RGB", (160, 256))
    values = steel.load()
    for y in range(steel.height):
        grain = rng.randrange(-12, 13)
        for x in range(steel.width):
            speck = rng.randrange(-3, 4)
            values[x, y] = tuple(channel + grain + speck for channel in STEEL)
    steel.save(folder / "rail-stainless.png")

    speckle = Image.new("RGB", (256, 256), (67, 82, 84))
    pen = ImageDraw.Draw(speckle)
    for _ in range(4200):
        x, y, shade = rng.randrange(256), rng.randrange(256), rng.randrange(36, 126)
        pen.point((x, y), fill=(shade - 4, shade, shade + 2))
    speckle.save(folder / "rail-floor.png")

    dark, cream, teal, amber = (12, 25, 27), (230, 230, 194), (29, 87, 83), (248, 185, 62)
    route = Image.new("RGB", (576, 104), dark)
    pen = ImageDraw.Draw(route)
    for x in range(4, route.width, 6):
        for y in range(4, route.height, 6):
            pen.point((x, y), fill=(45, 49, 34))
    pen.rounded_rectangle((12, 11, 92, 92), 12, outline=amber, width=5)
    label(pen, "P", (52, 52), 51, amber)
    label(pen, "PRAIRIE LOOP", (326, 53), 52, amber)
    route.save(folder / "rail-destination.png")

    plaque = Image.new("RGB", (512, 116), teal)
    pen = ImageDraw.Draw(plaque)
    route_mark(pen, 57, 56, 68, cream, teal)
    pen.line((109, 18, 109, 98), fill=amber, width=5)
    label(pen, "PRAIRIE LOOP", (300, 44), 46, cream)
    label(pen, "SHUTTLE  174", (299, 86), 26, cream)
    plaque.save(folder / "rail-plaque.png")

    diagram = Image.new("RGB", (576, 140), cream)
    pen = ImageDraw.Draw(diagram)
    pen.rectangle((0, 0, 575, 42), fill=teal)
    label(pen, "PRAIRIE LOOP SHUTTLE", (288, 22), 27, cream)
    pen.line((138, 81, 437, 81), fill=teal, width=8)
    for x, name in ((138, "PRAIRIE JUNCTION"), (437, "MARKET STREET")):
        pen.ellipse((x-9, 72, x+9, 90), fill=amber, outline=teal, width=3)
        label(pen, name, (x, 114), 21, dark)
    diagram.save(folder / "rail-diagram.png")


def materials(m):
    mat = {
        "steel": m.material("Satin brushed stainless steel", (.80, .83, .82), .46, .62,
                            base="rail-stainless.png"),
        "flute": m.material("Polished stainless steel raised ribs", (.58, .64, .63), .35, .68),
        "shadow": m.material("Recessed steel joint", (.18, .22, .22), .55, .56),
        "roof": m.material("Bead-blasted roof alloy", (.43, .48, .48), .65, .35),
        "paint": m.material("Prairie green coach enamel", (.023, .19, .172), .40, .20),
        "amber": m.material("Amber safety enamel", (.92, .49, .072), .52, .12),
        "ivory": m.material("Warm pale interior molded panels", (.76, .737, .65), .68, .04),
        "gray": m.material("Equipment casing", (.16, .21, .225), .70, .34),
        "dark": m.material("Charcoal weather seals and underframe", (.035, .048, .052), .76, .20),
        "tread": m.material("Speckled nonslip rubber floor", (.81, .87, .88), .88,
                            base="rail-floor.png"),
        "seat": m.material("Blue spruce seat vinyl", (.045, .173, .221), .64),
        "priority": m.material("Amber priority seat vinyl", (.549, .266, .059), .66),
        "glass": glass(m, "Transparent low-iron passenger glazing", (.56, .73, .73), .21),
        "cab_glass": glass(m, "Transparent laminated cab glazing", (.46, .65, .70), .26),
        "light": m.material("Opal LED lamp diffuser", (.78, .85, .81), .37),
        "marker": m.material("Ruby marker lens", (.55, .045, .026), .39),
        "screen": m.material("Amber LED destination screen", (1, 1, 1), .79,
                             base="rail-destination.png"),
        "badge": m.material("Prairie Loop silk screened plates", (1, 1, 1), .57,
                            base="rail-plaque.png"),
        "map": m.material("Porcelain line diagram", (1, 1, 1), .61,
                          base="rail-diagram.png"),
    }
    m.materials[mat["light"]]["emissiveFactor"] = [.65, .71, .69]
    m.materials[mat["marker"]]["emissiveFactor"] = [.42, .021, .012]
    display = m.materials[mat["screen"]]
    display["emissiveTexture"] = display["pbrMetallicRoughness"]["baseColorTexture"]
    display["emissiveFactor"] = [.53, .47, .29]
    return mat


def outside_panel(m, material, side, z0, z1, y0, y1, x=SIDE_X):
    side_quad(m, material, side, z0, z1, y0, y0, y1, y1, x, x)


def passenger_wall(m, mat, side):
    edges = (-7.14, -6.91, -5.75, -5.57, -4.31, -4.13, -2.88, -2.70, -1.26, -1.08,
             -DOOR_HALF, DOOR_HALF, 1.08, 1.26, 2.70, 2.88, 4.13, 4.31, 5.57, 5.75, 6.91, 7.14)
    for index, (start, end) in enumerate(zip(edges, edges[1:])):
        outside_panel(m, mat["steel"], side, start, end, DOOR_TOP, 2.865)
        if (start, end) == (-DOOR_HALF, DOOR_HALF):
            continue
        # The outer panels immediately beside the doorway contain the leaf pockets.
        inset = .040 if min(abs(start), abs(end)) < 1.36 else 0.
        panel_x = SIDE_X - inset
        for key, bottom, top in (("shadow", .53, .693), ("steel", .693, 1.267),
                                 ("amber", 1.267, 1.298), ("paint", 1.298, 1.488),
                                 ("steel", 1.488, 1.553), ("steel", 2.538, DOOR_TOP)):
            outside_panel(m, mat[key], side, start, end, bottom, top, panel_x)
        if index % 2:
            outside_panel(m, mat["dark"], side, start, end, 1.553, 1.609, panel_x)
            outside_panel(m, mat["dark"], side, start, end, 2.482, 2.538, panel_x)
            for z in (start+.021, end-.021):
                m.box(mat["dark"], (side*(1.235-inset), 2.043, z), (.052, .885, .046))
            outside_panel(m, mat["cab_glass" if index in (1, 19) else "glass"], side,
                          start+.039, end-.039, 1.589, 2.503, 1.219-inset)
        else:
            outside_panel(m, mat["steel"], side, start, end, 1.553, 2.538, panel_x)
            m.box(mat["ivory"], (side*(1.188-inset), 2.043, (start+end)/2),
                  (.08, .97, end-start))
        m.box(mat["ivory"], (side*(1.186-inset), 1.091, (start+end)/2),
              (.085, .927, end-start))

    for start, end, inset in ((-7.14, -2.70, 0.), (-2.70, -DOOR_HALF, .040),
                              (DOOR_HALF, 2.70, .040), (2.70, 7.14, 0.)):
        for altitude in (.767, .854, .941, 1.028, 1.115, 1.202):
            m.box(mat["shadow"], (side*(1.248-inset), altitude-.012, (start+end)/2),
                  (.008, .029, end-start))
            m.box(mat["flute"], (side*(1.252-inset), altitude, (start+end)/2),
                  (.014, .016, end-start))
        m.box(mat["dark"], (side*1.235, 2.874, (start+end)/2), (.057, .042, end-start))

    for z in (-6.9, -5.65, -4.22, -2.70, 2.70, 4.22, 5.65, 6.9):
        m.box(mat["shadow"], (side*1.254, 1.408, z), (.007, .178, .009))
    for z in (-2.70, 2.70):
        m.box(mat["steel"], (side*1.226, 1.662, z), (.042, 1.93, .014))
    for direction in (-1, 1):
        z = direction*(DOOR_HALF+.03)
        m.box(mat["dark"], (side*1.187, 1.625, z), (.068, 2.01, .046))
        m.box(mat["amber"], (side*1.218, 1.630, z+direction*.028), (.011, 1.97, .010))
    m.box(mat["dark"], (side*1.238, 2.659, 0), (.073, .057, 1.36))
    m.box(mat["amber"], (side*1.263, .608, 0), (.024, .024, 1.36))
    m.box(mat["tread"], (side*1.212, .596, 0), (.082, .045, 1.36))
    for z in (-.572, .572):
        m.box(mat["gray"], (side*1.256, 2.729, z), (.035, .101, .128))
        m.box(mat["light"], (side*1.271, 2.731, z), (.008, .029, .073))
    for z in (-5.22, 5.22):
        outside_panel(m, mat["badge"], side, z-.505, z+.505, 1.292, 1.521, 1.256)
    for z in (-1.17, 1.17):
        m.box(mat["dark"], (side*1.208, 1.637, z), (.018, .135, .087))
        m.box(mat["amber"], (side*1.219, 1.637, z), (.010, .056, .045))


def end_caps(m, mat):
    for sign in (-1, 1):
        rear = sign > 0
        for key, bottom, top in (("dark", .530, .729), ("steel", .729, 1.267),
                                 ("amber", 1.267, 1.305), ("paint", 1.305, 1.604),
                                 ("paint", 2.455, 2.850)):
            front_quad(m, mat[key], sign*END_Z, -.925, .925, bottom, top, rear=rear)
            for side in (-1, 1):
                z0, z1 = sorted((sign*7.14, sign*END_Z))
                x0, x1 = (SIDE_X, .925) if rear else (.925, SIDE_X)
                side_quad(m, mat[key], side, z0, z1, bottom, bottom, top, top, x0, x1)
        for side in (-1, 1):
            z0, z1 = sorted((sign*7.14, sign*END_Z))
            x0, x1 = (SIDE_X, .925) if rear else (.925, SIDE_X)
            side_quad(m, mat["paint"], side, z0, z1, 1.604, 1.604, 2.455, 2.455, x0, x1)

        for x in (-.907, -.083, .083, .907):
            m.box(mat["dark"], (x, 2.029, sign*7.382), (.059, .887, .062))
        for x0, x1 in ((-.889, -.105), (.105, .889)):
            front_quad(m, mat["cab_glass"], sign*7.378, x0, x1, 1.620, 2.447, rear=rear)
        for y in (1.61, 2.453):
            m.box(mat["dark"], (0, y, sign*7.385), (1.861, .039, .067))
        m.box(mat["paint"], (0, 2.029, sign*7.373), (.132, .845, .052))
        m.box(mat["dark"], (0., 2.653, sign*7.392), (1.68, .257, .036))
        front_quad(m, mat["screen"], sign*7.411, -.795, .795, 2.551, 2.754, rear=rear)
        m.box(mat["dark"], (0., .667, sign*7.417), (1.867, .124, .138))
        m.box(mat["gray"], (0., .659, sign*7.468), (.46, .105, .064))
        for x in (-.746, .746):
            m.box(mat["dark"], (x, 1.412, sign*7.405), (.287, .167, .059))
            for offset, key in ((-.060, "marker"), (.060, "light")):
                axle(m, mat[key], (x+offset, 1.416, sign*7.439), 2, .026, .046, 20)
            for y in (.819, .876, .933):
                m.box(mat["flute"], (x, y, sign*7.399), (.365, .014, .026))
        for x in (-.344, .344):
            rod(m, mat["dark"], (x, 1.644, sign*7.413), (x+.19, 2.072, sign*7.413),
                .009, .008, 8)
            rod(m, mat["dark"], (x+.035, 1.766, sign*7.413),
                (x+.206, 2.141, sign*7.413), .010, .010, 8)


def running_gear(m, mat):
    m.box(mat["gray"], (0, .528, 0), (2.34, .153, 14.31))
    for z in (-4.656, 4.656):
        mound = (.0, .344, z)
        m.box(mat["dark"], mound, (1.205, .222, 2.306))
        m.box(mat["gray"], (.0, .514, z), (1.895, .156, .681))
        for x in (-.87, .87):
            m.box(mat["gray"], (x, .346, z), (.21, .247, 1.991))
            for delta in (-.707, .707):
                axle(m, mat["dark"], (x, .356, z+delta), 0, .26, .127, 16)
                axle(m, mat["flute"], (x, .356, z+delta), 0, .285, .064, 16)
            for delta in (-.236, .236):
                axle(m, mat["dark"], (x, .441, z+delta), 1, .217, .088, 14)
                for y in (.364, .403, .442, .481, .520):
                    axle(m, mat["gray"], (x, y, z+delta), 1, .017, .092, 14)
        for delta in (-.722, .722):
            axle(m, mat["dark"], (0, .362, z+delta), 0, 1.71, .097, 14)
            for x in (-.755, .755):
                axle(m, mat["shadow"], (x, .362, z+delta), 0, .118, .362, 32)
                axle(m, mat["flute"], (x, .362, z+delta), 0, .127, .327, 32)

    for side in (-1, 1):
        for z in (-2.524, 2.524):
            m.box(mat["gray"], (side*.821, .321, z), (.605, .295, 1.284))
            m.box(mat["dark"], (side*1.130, .312, z), (.023, .176, 1.105))
            for index in range(12):
                m.box(mat["flute"], (side*1.148, .323, z-.47+.086*index),
                      (.016, .109, .025))
            m.box(mat["amber"], (side*1.151, .441, z+.383), (.009, .035, .229))


def interior(m, mat):
    m.box(mat["tread"], (0, .592, 0), (2.342, .056, 14.29))
    for side in (-1, 1):
        m.box(mat["amber"], (side*.588, .621, 0), (.012, .002, 11.85))
        for z in (-5.612, -5.086, -4.560, -4.034, -3.508, -2.982, -2.456, -1.930,
                  1.930, 2.456, 2.982, 3.508, 4.034, 4.560, 5.086, 5.612):
            priority = abs(z) < 2.0
            color = mat["priority" if priority else "seat"]
            round_corners(m, mat["ivory"], (side*.932, 1.014, z), (.474, .085, .482), .044)
            round_corners(m, color, (side*.906, 1.065, z), (.439, .079, .455), .039)
            round_corners(m, mat["ivory"], (side*1.115, 1.253, z), (.077, .416, .482), .034)
            round_corners(m, color, (side*1.080, 1.250, z), (.066, .342, .428), .031)
            m.box(mat["gray"], (side*.99, .864, z), (.085, .266, .077))
        for z in (-5.915, -1.640, -.927, .927, 1.640, 5.915):
            rod(m, mat["flute"], (side*.681, .630, z), (side*.681, 2.694, z), .024, .024)
            rod(m, mat["flute"], (side*.681, 1.220, z), (side*1.163, 1.220, z), .022, .022)
        for start, end in ((-5.915, -.927), (.927, 5.915)):
            rod(m, mat["flute"], (side*.570, 2.693, start), (side*.570, 2.693, end), .028, .028)
            for i in range(5):
                z = start+.44+i*1.02
                rod(m, mat["gray"], (side*.57, 2.690, z), (side*.57, 2.527, z), .017, .016, 8)
                rod(m, mat["gray"], (side*.57, 2.527, z), (side*.69, 2.446, z+.047), .013, .019, 8)
        for z in (-4.78, -2.41, 2.41, 4.78):
            outside_panel(m, mat["dark"], -side, -z-.555, -z+.555, 2.597, 2.811, -1.170)
            front = (side*1.163, 2.612, z-.488), (side*1.163, 2.612, z+.488), (
                side*1.163, 2.797, z+.488), (side*1.163, 2.797, z-.488)
            m.quad(mat["map"], front if side < 0 else (front[1], front[0], front[3], front[2]))
        for z in (-4.80, -2.42, 2.42, 4.80):
            m.box(mat["light"], (side*.901, 2.775, z), (.082, .040, 1.62))

    for sign in (-1, 1):
        z = sign*6.135
        m.box(mat["ivory"], (0., 1.035, z), (2.339, .840, .054))
        m.box(mat["ivory"], (0., 2.646, z), (2.339, .356, .054))
        for x in (-1.133, -.365, .365, 1.133):
            m.box(mat["gray"], (x, 1.944, z), (.074, 1.006, .053))
        for x in (-.736, .0, .736):
            front_quad(m, mat["cab_glass"], z, x-.323, x+.323, 1.456, 2.443, rear=sign < 0)
        m.box(mat["gray"], (0., 1.346, sign*7.077), (2.03, .227, .420))
        m.box(mat["dark"], (0., 1.465, sign*7.055), (2.04, .035, .478))
        m.box(mat["gray"], (-sign*.418, 1.502, sign*6.997), (.422, .123, .279))
        for j in range(5):
            m.box(mat["light"] if j % 3 == 0 else mat["amber"],
                  (-sign*.584+j*.086, 1.566, sign*6.941), (.035, .012, .027))
        axle(m, mat["dark"], (-sign*.429, .915, sign*6.532), 1, .583, .133, 16)
        round_corners(m, mat["seat"], (-sign*.429, 1.216, sign*6.591),
                      (.523, .124, .484), .044)
        round_corners(m, mat["seat"], (-sign*.429, 1.475, sign*6.399),
                      (.517, .477, .125), .032)


def railcar(folder):
    m = Model("transit174-railcar", folder)
    mat = materials(m)
    running_gear(m, mat)
    for side in (-1, 1):
        passenger_wall(m, mat, side)
    end_caps(m, mat)
    interior(m, mat)
    return m


def railleaf(folder):
    m = Model("transit174-railleaf", folder)
    mat = materials(m)
    for y, height, key in ((.641, .036, "dark"), (.947, .582, "steel"),
                           (1.271, .064, "amber"), (1.388, .170, "paint"),
                           (1.536, .126, "steel"), (2.525, .040, "dark"),
                           (2.583, .078, "steel")):
        m.box(mat[key], (0, y, 0), (.035, height, 2*LEAF_HALF))
    for corner in (-1, 1):
        m.box(mat["dark"], (0, 2.033, corner*.312), (.042, .923, .044))
        m.box(mat["steel"], (0, 2.034, corner*.267), (.036, .875, .046))
    outside_panel(m, mat["glass"], 1, -.246, .246, 1.587, 2.520, 0.)
    for side in (-1, 1):
        for y in (.755, .827, .899, .971, 1.043, 1.115, 1.187):
            m.box(mat["flute"], (side*.018, y, 0.), (.007, .014, .632))
        m.box(mat["gray"], (side*.018, 1.694, 0.), (.008, .113, .138))
        m.box(mat["light"], (side*.022, 1.700, 0.), (.004, .047, .052))
    return m


def railroof(folder):
    m = Model("transit174-railroof", folder)
    mat = materials(m)
    arc = [(-1.27, 2.858), (-1.257, 2.958), (-1.150, 3.073), (-.942, 3.150),
           (-.622, 3.194), (-.28, 3.216), (.28, 3.216), (.622, 3.194),
           (.942, 3.150), (1.150, 3.073), (1.257, 2.958), (1.27, 2.858)]
    belts = [(-7.39, .734), (-7.14, 1.), (7.14, 1.), (7.39, .734)]
    for (z0, scale0), (z1, scale1) in zip(belts, belts[1:]):
        for index, ((x0, y0), (x1, y1)) in enumerate(zip(arc, arc[1:])):
            material = mat["shadow" if index in (0, 10) else "roof"]
            m.quad(material, ((x0*scale1, y0, z1), (x1*scale1, y1, z1),
                              (x1*scale0, y1, z0), (x0*scale0, y0, z0)))
    for sign in (-1, 1):
        for (x0, y0), (x1, y1) in zip(arc, arc[1:]):
            if x0 == -1.27 or x1 == 1.27:
                continue
            face = ((x1*.734, 2.854, sign*END_Z), (x0*.734, 2.854, sign*END_Z),
                    (x0*.734, y0, sign*END_Z), (x1*.734, y1, sign*END_Z))
            m.quad(mat["steel"], face if sign < 0 else (face[1], face[0], face[3], face[2]))
    m.box(mat["ivory"], (0, 2.884, 0), (2.435, .040, 14.304))
    for side in (-1, 1):
        for x, y in ((.62, 3.197), (.94, 3.154), (1.149, 3.074)):
            rod(m, mat["flute"], (side*x, y, -7.05), (side*x, y, 7.05), .009, .009, 8)
        for z in (-5.295, -2.890, 2.890, 5.295):
            m.box(mat["dark"], (side*.776, 3.172, z), (.266, .030, 1.192))
            for i in range(10):
                m.box(mat["steel"], (side*.776, 3.192, z-.507+i*.113), (.219, .023, .036))
    for z in (-3.97, 3.97):
        round_corners(m, mat["gray"], (0, 3.229, z), (1.013, .098, 1.655), .112)
        for delta in (-.366, .366):
            axle(m, mat["dark"], (0, 3.282, z+delta), 1, .030, .291, 32)
            for x in (-.20, -.15, -.10, -.05, 0., .05, .10, .15, .20):
                chord = (.265**2-x*x)**.5
                rod(m, mat["flute"], (x, 3.302, z+delta-chord),
                    (x, 3.302, z+delta+chord), .009, .009, 8)
    for z in (-6.805, 6.805):
        m.box(mat["gray"], (0, 3.245, z), (.279, .062, .345))
        m.box(mat["dark"], (0, 3.283, z), (.132, .028, .094))
    return m


def railoperator(folder):
    m = Model("transit174-railoperator", folder)
    cloth = m.material("Midnight blue operator uniform", (.041, .094, .170), .88)
    vest = m.material("Blue spruce jacket panels", (.055, .194, .209), .85)
    skin = m.material("Warm brown complexion", (.447, .252, .161), .72)
    hair = m.material("Dark brown close-cropped hair", (.047, .031, .025), .87)
    dark = m.material("Black boots and headset", (.033, .045, .049), .79)
    bright = m.material("Gold identification badge", (.91, .59, .17), .57, .14)
    axle(m, skin, (.436, 1.782, -6.681), 1, .214, .113, 16)
    axle(m, hair, (.436, 1.895, -6.671), 1, .070, .118, 16)
    axle(m, dark, (.436, 1.849, -6.653), 0, .245, .047, 12)
    m.box(skin, (.436, 1.792, -6.786), (.069, .051, .051))
    rod(m, dark, (.560, 1.849, -6.681), (.519, 1.767, -6.797), .011, .008)
    rod(m, skin, (.436, 1.680, -6.682), (.436, 1.737, -6.685), .057, .057)
    round_corners(m, cloth, (.436, 1.476, -6.593), (.400, .427, .252), .063)
    round_corners(m, vest, (.436, 1.518, -6.706), (.314, .268, .057), .023)
    m.box(bright, (.526, 1.580, -6.739), (.046, .027, .007))
    for side in (-1, 1):
        x = .436+side*.149
        rod(m, cloth, (x, 1.582, -6.611), (x+side*.073, 1.418, -6.794), .070, .058, 14)
        rod(m, vest, (x+side*.073, 1.418, -6.794), (x, 1.519, -6.950), .059, .040, 14)
        rod(m, skin, (x, 1.519, -6.950), (x-side*.008, 1.532, -7.020), .044, .035, 12)
        rod(m, cloth, (x, 1.264, -6.584), (x, 1.169, -6.962), .089, .080, 14)
        rod(m, cloth, (x, 1.169, -6.962), (x, .736, -6.967), .080, .046, 14)
        round_corners(m, dark, (x, .668, -7.022), (.129, .084, .273), .036)
    return m


def configure(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Loop double-ended railcar"
    if not doc["images"]:
        for name in ("images", "textures", "samplers"):
            del doc[name]


BOUNDS = {
    "railcar": ((-1.275, 0., -7.500), (1.275, 2.895, 7.500)),
    "railroof": ((-1.275, 2.850, -7.39), (1.275, 3.340, 7.39)),
    "railleaf": ((-.024, SILL_Y, -LEAF_HALF), (.024, DOOR_TOP, LEAF_HALF)),
    "railoperator": ((.150, .620, -7.220), (.740, 1.950, -6.420)),
}


def measure(path):
    raw = path.read_bytes()
    assert unpack_from("<4sII", raw) == (b"glTF", 2, len(raw))
    size, kind = unpack_from("<I4s", raw, 12)
    assert kind == b"JSON"
    doc, data = json.loads(raw[20:20+size]), raw[28+size:]
    images = doc.get("images", [])
    assert all("uri" not in image for image in images)
    points, triangles = [], []
    for primitive in doc["meshes"][0]["primitives"]:
        vertices = stream(doc, data, primitive["attributes"]["POSITION"], "<3f")
        indices = [i for (i,) in stream(doc, data, primitive["indices"], "<H")]
        points.extend(vertices)
        triangles.extend([vertices[i] for i in indices[k:k+3]] for k in range(0, len(indices), 3))
    lo, hi = [min(a) for a in zip(*points)], [max(a) for a in zip(*points)]
    name = path.stem.removeprefix("transit174-")
    low, high = BOUNDS[name]
    assert all(a-.0001 <= b <= c+.0001 for a, b, c in zip(low, lo, high)), (name, lo, hi)
    assert all(a-.0001 <= b <= c+.0001 for a, b, c in zip(low, hi, high)), (name, lo, hi)

    check = {}
    if name == "railcar":
        lane = ((0, -1.275, 1.275), (1, SILL_Y+.004, DOOR_TOP-.017),
                (2, -DOOR_HALF+.015, DOOR_HALF-.015))
        assert not any(box_clip(triangle, lane) for triangle in triangles), \
            "The passenger doors need a continuous clear lane at both sides."
        for side in (-1, 1):
            x0, x1 = sorted((side*1.227, side*1.275))
            sweep = ((0, x0, x1), (1, .623, 2.622), (2, -1.356, 1.356))
            assert not any(box_clip(triangle, sweep) for triangle in triangles), \
                "The coach shell must clear the door leaf throughout its slide."
        for x in (-.755, .755):
            assert any(abs(a[0]-x)<.07 and abs(a[1])<.0001 for a in points), \
                "The steel wheel treads must meet both railheads."
        check["clear_cross_car_lane_m"] = [2.55, 1.989, 1.33]
        check["wheel_tread_centers_m"] = [-.755, .755]
    if name == "railleaf":
        center, travel = .342, .68
        assert center+hi[2] < DOOR_HALF and center+lo[2] > 0
        assert center+travel+lo[2] > DOOR_HALF
        check["leaves_at_x_m"] = [-1.251, 1.251]
        check["leaves_at_z_m"] = [-center, center]
        check["door_travel_m"] = travel
    return {
        "min_m": [round(x, 5) for x in lo],
        "max_m": [round(x, 5) for x in hi],
        "triangles": len(triangles),
        "embedded_images": len(images),
        "sha256": sha256(raw).hexdigest(),
        **check,
    }


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    receipt = {}
    with TemporaryDirectory(prefix="transit174-") as temp:
        folder = Path(temp)
        artwork(folder)
        for build in (railcar, railroof, railleaf, railoperator):
            model = build(folder)
            model.write(args.output, configure_scene=configure)
            path = args.output / (model.name + ".glb")
            receipt[path.name] = measure(path)
    if args.audit:
        args.audit.parent.mkdir(exist_ok=True, parents=True)
        args.audit.write_text(json.dumps(receipt, indent=2)+"\n", encoding="utf-8")


if __name__ == "__main__":
    main()
