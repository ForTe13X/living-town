"""Build the Prairie Air landside shuttle and sheltered waiting area.

Coordinates are metres. The shuttle and its roof sit on the centerline with
the nose at -Z. Mount the sliding leaf at X=1.066, Z=-1.40 on the same vertical
datum. It opens by moving 1 m back (+Z). The 0.94 m opening begins at Y=.35.
The shelter is centered on grade, with its clear public face along -Z.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import cos, sin, sqrt, tau
from pathlib import Path
from random import Random
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_grocer166_van import box_clip
from build_retail154_sales import stream
from build_transit172 import front_quad, glass, side_quad
from build_woodworks import axle, profile_box, turn


NOSE = -3.05
TAIL = 3.05
BODY_X = 1.035
DOOR_X = 1.066
DOOR_Z = -1.40
DOOR_HALF = .47
DOOR_SLIDE = 1.
SILL = .35
DOOR_TOP = 2.23
EAVE = 2.31
WHEEL_R = .337
AXLES = (-2.29, 1.88)
NAVY = (25, 49, 61)
IVORY = (247, 239, 212)
AMBER = (235, 177, 79)


def write_art(folder):
    rng = Random(176)
    for name, base, rough in [
        ("enamel", (194, 197, 187), 4),
        ("slate", (77, 104, 112), 6),
        ("rubber", (66, 66, 61), 9),
        ("fabric", (61, 100, 115), 10),
        ("timber", (154, 108, 68), 5),
    ]:
        image = Image.new("RGB", (128, 128))
        pixels = image.load()
        for y in range(128):
            row = rng.randrange(-10, 11)
            for x in range(128):
                noise = rng.randint(-rough, rough)
                if name == "fabric":
                    noise += 7 * (int(x % 4 == 1) - int(y % 4 == 1))
                elif name == "timber":
                    noise += row + int(7 * sin(y * .48 + x * .021))
                elif name == "enamel":
                    noise += int(5 * cos(y / 22) + 4 * sin(x / 28))
                pixels[x, y] = tuple(max(0, min(255, ch + noise)) for ch in base)
        image.save(folder / f"{name}.png")

    def letter(canvas, text, at, size, fill, anchor="mm"):
        canvas.text(at, text, font=ImageFont.load_default(size=size), fill=fill,
                    anchor=anchor)

    page = Image.new("RGB", (800, 160), NAVY)
    pen = ImageDraw.Draw(page)
    pen.rounded_rectangle((5, 5, 794, 154), radius=12, outline=IVORY, width=4)
    pen.polygon(((35, 116), (79, 43), (126, 116)), fill=AMBER)
    pen.line(((39, 122), (133, 122)), fill=AMBER, width=4)
    letter(pen, "PRAIRIE AIR", (440, 55), 57, IVORY)
    letter(pen, "GROUND SHUTTLE", (440, 113), 36, AMBER)
    page.resize((1024, 256), Image.Resampling.LANCZOS).save(folder / "livery.png")

    page = Image.new("RGB", (512, 118), (20, 27, 27))
    pen = ImageDraw.Draw(page)
    for x in range(13, 507, 9):
        for y in range(13, 107, 9):
            pen.point((x, y), (49, 48, 31))
    letter(pen, "AIRPORT LINK", (256, 60), 52, AMBER)
    page.resize((512, 128), Image.Resampling.LANCZOS).save(folder / "display.png")

    board = Image.new("RGB", (740, 274), IVORY)
    pen = ImageDraw.Draw(board)
    pen.rectangle((0, 0, 739, 88), fill=NAVY)
    pen.rectangle((0, 88, 739, 94), fill=AMBER)
    letter(pen, "PRAIRIE AIR", (370, 43), 41, IVORY)
    letter(pen, "GROUND SHUTTLE", (370, 176), 56, NAVY)
    letter(pen, "WAIT HERE FOR PICKUP", (370, 239), 26, NAVY)
    board.resize((1024, 512), Image.Resampling.LANCZOS).save(folder / "shelter-board.png")


def common(m, *keys):
    palette = {
        "metal": ("Blue grey powder-coated framework", (.29, .39, .45), .58, .32, "slate.png"),
        "light": ("Warm satin vehicle enamel", (.96, .93, .80), .43, .18, "enamel.png"),
        "edge": ("Dark perimeter channels", (.074, .107, .124), .57, .31, "slate.png"),
        "rubber": ("Non-slip rubber", (1, 1, 1), .91, 0., "rubber.png"),
        "alloy": ("Drawn aluminium trim", (.59, .65, .67), .40, .49, "enamel.png"),
        "blue": ("Desaturated steel-blue lower panels", (.29, .48, .59), .53, .16, "slate.png"),
        "fabric": ("Woven slate-blue seat facing", (1, 1, 1), .90, 0., "fabric.png"),
        "step": ("Warm grip strip", (.84, .53, .16), .53, 0., None),
        "lamp": ("Clear headlamp lens", (.84, .88, .75), .29, 0., None),
        "red": ("Deep red light lenses", (.62, .055, .033), .36, 0., None),
        "livery": ("Prairie Air ground transport identity", (1, 1, 1), .57, 0., "livery.png"),
    }
    selected = keys or (*palette, "glass")
    mat = {key: m.material(*palette[key]) for key in selected if key != "glass"}
    if "glass" in selected:
        mat["glass"] = glass(m, "Blue laminated glazing", (.22, .35, .43), .31)
    return mat


def running_gear(m, mat):
    for z in AXLES:
        axle(m, mat["edge"], (0, WHEEL_R, z), 0, 1.76, .012)
        for sign in (-1, 1):
            axle(m, mat["edge"], (sign*.813, WHEEL_R, z), 0, .138, .054)
            profile = ((-.119, .232), (-.119, .303), (-.100, .328), (-.077, WHEEL_R),
                       (.077, WHEEL_R), (.100, .328), (.119, .303), (.119, .232))
            turn(m, mat["rubber"], (sign * .920, WHEEL_R, z), 0, profile, 28)
            axle(m, mat["edge"], (sign * 1.04, WHEEL_R, z), 0, .014, .243)
            axle(m, mat["alloy"], (sign * 1.051, WHEEL_R, z), 0, .020, .207)
            axle(m, mat["blue"], (sign * 1.064, WHEEL_R, z), 0, .024, .157)
            axle(m, mat["alloy"], (sign * 1.078, WHEEL_R, z), 0, .021, .068)
            for i in range(6):
                a = i * tau / 6
                axle(m, mat["alloy"],
                     (sign * 1.077, WHEEL_R+.104*sin(a), z+.104*cos(a)), 0, .013, .016, 6)
    m.box(mat["edge"], (0, .245, .05), (1.54, .150, 5.55))


def width(z):
    return min(BODY_X, .948 + .215 * min(z-NOSE, TAIL-z))


def foot(z):
    return max([.354] + [
        WHEEL_R + sqrt(max(0., .395**2 - (z - axle_z)**2))
        for axle_z in AXLES if abs(z - axle_z) <= .395
    ])


def flank(m, mat, sign):
    # Each shell strip is open at the wheel wells and at the passenger threshold.
    start, end = DOOR_Z-DOOR_HALF, DOOR_Z+DOOR_HALF
    stations = sorted(set((NOSE, -2.65, -2.18, start, end, 2.65, TAIL,
                           *(c + .395*k/10 for c in AXLES for k in range(-10, 11)))))
    for z0, z1 in zip(stations, stations[1:]):
        x0, x1 = width(z0), width(z1)
        if sign > 0 and start <= z0 and z1 <= end:
            side_quad(m, mat["edge"], sign, z0, z1, DOOR_TOP, DOOR_TOP, EAVE, EAVE, x0, x1)
            continue
        low0, low1 = foot(z0), foot(z1)
        band0, band1 = low0 + .11, low1 + .11
        side_quad(m, mat["edge"], sign, z0, z1, low0, low1, band0, band1, x0, x1)
        side_quad(m, mat["blue"], sign, z0, z1, band0, band1, .856, .856, x0, x1)
        side_quad(m, mat["light"], sign, z0, z1, .856, .856, 1.219, 1.219, x0, x1)
        side_quad(m, mat["step"], sign, z0, z1, .862, .862, .872, .872, x0+.003, x1+.003)

    windows = ((-2.57, -1.93), (-.81, .57), (.68, 1.68), (1.80, 2.70))
    if sign < 0:
        windows = ((-2.57, -1.72), (-1.61, -.26), (-.14, 1.36), (1.49, 2.70))
    stations = sorted(set((NOSE, -2.57, start, end, TAIL, *(z for w in windows for z in w))))
    for z0, z1 in zip(stations, stations[1:]):
        if sign > 0 and start <= z0 and z1 <= end:
            continue
        x0, x1 = width(z0), width(z1)
        inside = any(a < (z0+z1)/2 < b for a, b in windows)
        if inside:
            side_quad(m, mat["edge"], sign, z0, z1, 1.219, 1.219, 1.294, 1.294, x0, x1)
            side_quad(m, mat["glass"], sign, z0, z1, 1.294, 1.294, 2.146, 2.146, x0-.005, x1-.005)
            side_quad(m, mat["edge"], sign, z0, z1, 2.146, 2.146, 2.196, 2.196, x0, x1)
            side_quad(m, mat["light"], sign, z0, z1, 2.196, 2.196, EAVE, EAVE, x0, x1)
        elif z1 > -2.57:
            side_quad(m, mat["light"], sign, z0, z1, 1.219, 1.219, EAVE, EAVE, x0, x1)
    for z in (-2.57, 2.70):
        m.box(mat["edge"], (sign*width(z), 1.738, z), (.021, .914, .049))
    label_start, label_end = (.39, 2.37) if sign > 0 else (-.64, 1.34)
    side_quad(m, mat["livery"], sign, label_start, label_end, .879, .879,
              1.205, 1.205, 1.040, 1.040)
    for z in (-2.67, 2.79):
        m.box(mat["step"], (sign*width(z), .762, z), (.014, .039, .105))
    if sign > 0:
        for z in (start-.024, end+.024):
            m.box(mat["edge"], (1.021, 1.29, z), (.057, 1.881, .045))
        m.box(mat["alloy"], (.792, SILL-.011, DOOR_Z), (.485, .034, .934))
        m.box(mat["step"], (1.010, SILL+.008, DOOR_Z), (.038, .015, .931))
        # The outer guide continues along the exact path taken by the sliding leaf.
        m.box(mat["alloy"], (1.043, 2.245, -.91), (.040, .037, 1.99))
        for z in (-.904, -.710):
            rod(m, mat["step"], (.90, .402, z), (.90, 1.424, z), .018, .018, 10)


def ends(m, mat):
    for sign in (-1, 1):
        z = sign * 3.012
        m.box(mat["edge"], (0, .41, z), (1.860, .176, .076))
        m.box(mat["light"], (0, .792, z), (1.856, .588, .041))
        for x in (-.753, .753):
            m.box(mat["edge"], (x, .922, z), (.31, .219, .043))
            m.box(mat["lamp"] if sign < 0 else mat["red"],
                  (x, .97, z+sign*.03), (.269, .085, .013))
            m.box(mat["step"], (x, .871, z+sign*.03), (.235, .039, .013))
    m.box(mat["edge"], (0, .687, -3.028), (1.118, .223, .015))
    for y in (.610, .650, .690, .730, .770):
        m.box(mat["alloy"], (0, y, -3.039), (1.045, .012, .013))
    # Raked windshield and its broad A pillars are part of the coach shell.
    for sign in (-1, 1):
        points = ((sign*.931, 1.08, -3.020), (sign*width(-2.57), 1.219, -2.57),
                  (sign*width(-2.57), EAVE, -2.57), (sign*.94, EAVE, -2.55))
        m.quad(mat["light"], points if sign < 0 else points[::-1])
        rod(m, mat["edge"], (sign*.92, 1.079, -3.008), (sign*.963, 2.215, -2.55),
            .043, .036, 9)
    windshield = ((.904, 1.077, -3.025), (-.904, 1.077, -3.025),
                  (-.942, 2.216, -2.552), (.942, 2.216, -2.552))
    m.quad(mat["glass"], windshield)
    rod(m, mat["edge"], (-.92, 1.08, -3.020), (.92, 1.08, -3.020), .030, .030)
    rod(m, mat["edge"], (-.955, 2.22, -2.55), (.955, 2.22, -2.55), .032, .032)
    m.box(mat["edge"], (0, 2.266, -2.55), (1.93, .091, .053))
    display = m.material("Amber airport route display", (1, 1, 1), .46, base="display.png")
    m.box(mat["edge"], (0, 2.093, -2.655), (1.116, .159, .057))
    front_quad(m, display, -2.688, -.539, .539, 2.036, 2.149)
    for x in (-.43, .43):
        rod(m, mat["edge"], (x-.19, 1.115, -3.014), (x+.30, 1.181, -2.981),
            .013, .013, 8)
    # Glazed double rear baggage access.
    for x0, x1 in [(-.828, -.045), (.045, .828)]:
        front_quad(m, mat["glass"], 3.022, x0, x1, 1.171, 2.152, rear=True)
        m.box(mat["edge"], ((x0+x1)*.5, 2.206, 3.012), (x1-x0+.027, .114, .049))
        m.box(mat["light"], ((x0+x1)*.5, 1.140, 3.006), (x1-x0+.03, .062, .032))
    for x in (-.883, 0., .883):
        m.box(mat["edge"], (x, 1.67, 3.012), (.101, 1.08, .049))
    m.box(mat["alloy"], (0, 1.084, 3.034), (.182, .029, .030))


def seat(m, mat, x, z, driver=False):
    shell = mat["edge"] if driver else mat["metal"]
    y = .82 if driver else .77
    m.box(shell, (x, .561, z), (.12, .407, .20))
    round_corners(m, mat["fabric"], (x, y, z), (.442, .118, .448), .053)
    round_corners(m, shell, (x, y+.268, z+.197), (.46, .552, .112), .049)
    round_corners(m, mat["fabric"], (x, y+.253, z+.142), (.419, .487, .088), .039)
    round_corners(m, mat["fabric"], (x, y+.549, z+.197), (.245, .173, .104), .040)
    for sign in (-1, 1):
        m.box(mat["edge"], (x+sign*.238, y+.174, z-.018), (.038, .043, .25))
        m.box(mat["alloy"], (x+sign*.238, y+.126, z+.078), (.019, .120, .045))


def cabin(m, mat):
    m.box(mat["rubber"], (0, SILL-.031, -.05), (1.913, .062, 5.69))
    # Wheelhouse liners close the gaps above the deck without filling the wheel arches.
    for sign in (-1, 1):
        for z in AXLES:
            arch = [(SILL-.007, z-.394)]
            arch.extend(
                (SILL + .391 * sin(tau*i/36), z - .394 * cos(tau*i/36))
                for i in range(19)
            )
            arch.append((SILL-.007, z+.394))
            profile_box(m, mat["rubber"], tuple(sorted((sign*.733, sign*1.019))), arch)
        sill_segments = ((-2.78, 2.875),)
        if sign > 0:
            sill_segments = ((-2.78, DOOR_Z-DOOR_HALF), (DOOR_Z+DOOR_HALF, 2.875))
        for z0, z1 in sill_segments:
            m.box(mat["edge"], (sign*.980, .454, (z0+z1)/2), (.059, .224, z1-z0))
    m.box(mat["alloy"], (0, SILL+.006, .390), (.420, .012, 4.10))
    m.box(mat["rubber"], (0, SILL+.012, .390), (.393, .012, 4.07))
    seat(m, mat, -.610, -1.985, driver=True)
    for z in (-.72, .23, 1.13, 2.01):
        seat(m, mat, -.63, z)
    for z in (-.44, .59, 1.62):
        seat(m, mat, .63, z)
    round_corners(m, mat["edge"], (0, 1.154, -2.703), (1.735, .218, .401), .044)
    m.box(mat["alloy"], (.168, 1.249, -2.659), (.362, .046, .125))
    m.box(mat["glass"], (.168, 1.277, -2.659), (.323, .018, .098))
    rod(m, mat["edge"], (-.56, 1.059, -2.581), (-.56, 1.253, -2.424), .043, .029)

    def steering_rim(angle):
        return (-.56+.164*cos(angle), 1.28+.143*sin(angle), -2.424-.077*sin(angle))

    for i in range(18):
        a, b = tau*i/18, tau*(i+1)/18
        rod(m, mat["edge"], steering_rim(a), steering_rim(b), .017, .017, 7)
    # Rear restraint bay holds small luggage beside the seating, away from the doorway.
    m.box(mat["rubber"], (.585, .438, 2.539), (.704, .174, .530))
    for x in (.252, .909):
        for z in (2.305, 2.798):
            rod(m, mat["alloy"], (x, .502, z), (x, .905, z), .018, .018, 10)
    for x in (.252, .909):
        rod(m, mat["alloy"], (x, .904, 2.305), (x, .904, 2.798), .019, .019, 10)
    rod(m, mat["alloy"], (.252, .904, 2.798), (.909, .904, 2.798), .019, .019, 10)


def shuttle(folder):
    m = Model("airport176-shuttle", folder)
    mat = common(m)
    for surface in ("light", "edge", "blue"):
        m.materials[mat[surface]]["doubleSided"] = True
    running_gear(m, mat)
    for side in (-1, 1):
        flank(m, mat, side)
    ends(m, mat)
    cabin(m, mat)
    return m


def roof(folder):
    m = Model("airport176-shuttle-roof", folder)
    mat = common(m, "light", "alloy", "edge", "lamp")
    sections = (
        (-2.586, .977, .904, EAVE, 2.410),
        (-2.382, 1.034, .925, EAVE, 2.555),
        (-2.105, 1.034, .920, EAVE, 2.601),
        (2.735, 1.034, .920, EAVE, 2.601),
        (2.995, .955, .880, EAVE, 2.494),
    )
    for (z0, a0, b0, y0, top0), (z1, a1, b1, y1, top1) in zip(sections, sections[1:]):
        m.quad(mat["light"], ((-b0, top0, z0), (-b1, top1, z1),
                              (b1, top1, z1), (b0, top0, z0)))
        m.quad(mat["alloy"], ((a0, y0, z0), (a1, y1, z1),
                              (-a1, y1, z1), (-a0, y0, z0)))
        for sign in (-1, 1):
            face = ((sign*a0, y0, z0), (sign*b0, top0, z0),
                    (sign*b1, top1, z1), (sign*a1, y1, z1))
            m.quad(mat["light"], face if sign > 0 else face[::-1])
            m.box(mat["edge"], (sign*(a0+a1)/2, EAVE-.013, (z0+z1)/2),
                  (.021, .026, z1-z0))
    for end, sign in ((sections[0], -1), (sections[-1], 1)):
        z, a, b, y, top = end
        face = ((a, y, z), (-a, y, z), (-b, top, z), (b, top, z))
        m.quad(mat["light"], face if sign < 0 else face[::-1])
    round_corners(m, mat["alloy"], (0, 2.620, 1.812), (.868, .039, .61), .084)
    for x in (-.206, .206):
        axle(m, mat["edge"], (x, 2.641, 1.82), 1, .010, .142, 20)
        for z in (1.74, 1.78, 1.82, 1.86, 1.90):
            m.box(mat["alloy"], (x, 2.65, z), (.210, .014, .012))
    for z in (-1.10, .48, 2.07):
        m.box(mat["edge"], (0, EAVE-.016, z), (.232, .032, .584))
        m.box(mat["lamp"], (0, EAVE-.032, z), (.187, .012, .537))
    return m


def door(folder):
    m = Model("airport176-shuttle-door", folder)
    mat = common(m, "light", "edge", "blue", "step", "glass")
    for z in (-.449, .449):
        m.box(mat["edge"], (0, 1.31, z), (.035, 1.855, .042))
    for y in (.383, 1.272, 2.205):
        m.box(mat["edge"], (0, y, 0), (.036, .051, .901))
    m.box(mat["light"], (0, .840, 0), (.031, .860, .862))
    m.box(mat["blue"], (.015, .553, 0), (.006, .262, .862))
    m.box(mat["step"], (.0155, .729, 0), (.007, .027, .862))
    m.box(mat["glass"], (0, 1.727, 0), (.022, .871, .854))
    m.box(mat["edge"], (.012, 1.135, -.307), (.019, .044, .152))
    return m


def shelter(folder):
    m = Model("airport176-shelter", folder)
    mat = common(m, "alloy", "edge", "metal", "glass", "lamp", "blue")
    canopy = m.material("Warm zinc canopy sheet", (.67, .70, .72), .48, .33,
                        base="enamel.png")
    wood = m.material("Graphite-framed oiled white oak slats", (1, 1, 1), .76,
                      base="timber.png")
    board = m.material("Prairie Air shelter direction sign", (1, 1, 1), .65,
                       base="shelter-board.png")
    for x in (-2.746, -.915, .915, 2.746):
        m.box(mat["alloy"], (x, .033, .873), (.230, .066, .215))
        m.box(mat["edge"], (x, .081, .873), (.180, .053, .190))
        m.box(mat["metal"], (x, 1.285, .873), (.116, 2.402, .123))
        for dx in (-.075, .075):
            for dz in (-.072, .072):
                axle(m, mat["edge"], (x+dx, .071, .873+dz), 1, .028, .015, 7)
        # Back columns bear the full depth of each welded tapered cantilever.
        profile_box(m, mat["metal"], (x-.051, x+.051),
                    [(2.401, -.926), (2.252, .854), (2.532, .854), (2.490, -.926)])
        rod(m, mat["alloy"], (x, 2.483, .082), (x, 2.273, .854), .026, .021, 8)
    for x0, x1 in ((-2.677, -.984), (-.846, .846), (.984, 2.677)):
        front_quad(m, mat["glass"], .883, x0, x1, .36, 2.231)
        for y in (1.113, 1.167):
            front_quad(m, mat["lamp"], .881, x0+.006, x1-.006, y, y+.017)
    for y in (.340, 2.245):
        m.box(mat["edge"], (0, y, .882), (5.56, .065, .093))
    profile_box(m, canopy, (-3., 3.),
                [(2.468, -.999), (2.393, .978), (2.525, .978), (2.597, -.999)])
    m.box(mat["blue"], (0, 2.531, -.9836), (5.984, .163, .032))
    m.box(mat["alloy"], (0, 2.622, -.987), (5.988, .016, .023))
    for x in (-2.42, -1.62, -.812, 0., .812, 1.62, 2.42):
        profile_box(m, mat["alloy"], (x-.018, x+.018),
                    [(2.594, -.945), (2.521, .944), (2.548, .944), (2.621, -.945)])
    m.box(mat["metal"], (0, 2.425, .966), (5.94, .066, .050))
    m.box(mat["alloy"], (-2.741, 1.350, .943), (.035, 2.154, .037))
    for x in (-2.35, -.817):
        m.box(mat["edge"], (x, .238, .604), (.074, .476, .188))
        m.box(mat["metal"], (x, .607, .777), (.063, .414, .071))
        m.box(mat["metal"], (x, .436, .487), (.071, .065, .511))
    for z in (.264, .365, .466, .567, .668):
        m.box(wood, (-1.58, .497, z), (1.774, .055, .088))
    for y in (.667, .774, .881):
        m.box(wood, (-1.58, y, .755), (1.766, .082, .044))
    # The opposite side nests a low baggage rack against the rear glass.
    for x in (1.480, 2.561):
        m.box(mat["edge"], (x, .194, .63), (.068, .388, .264))
    for z in (.379, .461, .543, .625, .707):
        m.box(wood, (2.020, .408, z), (1.285, .047, .067))
    m.box(mat["metal"], (1.958, 1.559, .819), (1.461, .542, .041))
    front_quad(m, board, .797, 1.247, 2.667, 1.304, 1.812)
    sign_z = -.9999
    m.quad(board, ((.747, 2.465, sign_z), (-.747, 2.465, sign_z),
                   (-.747, 2.596, sign_z), (.747, 2.596, sign_z)), (0., 0., 1., .324))
    return m


def configured(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Air landside kit"
    doc["asset"]["extras"] = {"metersPerUnit": 1.0}


def inspect(path):
    raw = path.read_bytes()
    length = unpack_from("<I", raw, 12)[0]
    doc, payload = json.loads(raw[20:20+length]), raw[28+length:]
    assert not any("uri" in image for image in doc.get("images", []))
    triangles = []
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            vertices = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
            indices = [i for (i,) in stream(doc, payload, primitive["indices"], "<H")]
            triangles.extend(tuple(vertices[i] for i in indices[k:k+3])
                             for k in range(0, len(indices), 3))
    axes = tuple(zip(*(p for tri in triangles for p in tri)))
    low, high = [min(a) for a in axes], [max(a) for a in axes]
    claim = (.022, 2.24, .47) if path.stem.endswith("-door") else (
        (3., 2.65, 1.) if path.stem.endswith("-shelter") else (1.09, 2.70, 3.05)
    )
    epsilon = .00003
    assert low[1] >= -epsilon and high[1] <= claim[1]+epsilon
    assert max(-low[0], high[0]) <= claim[0]+epsilon, (path.name, low, high)
    assert max(-low[2], high[2]) <= claim[2]+epsilon, (path.name, low, high)
    assert 0 < len(triangles) < 18000
    point = path.stem
    if point.endswith("-shuttle"):
        clear = ((0, .72, 1.090), (1, SILL+.023, DOOR_TOP-.022),
                 (2, DOOR_Z-DOOR_HALF+.025, DOOR_Z+DOOR_HALF-.025))
        assert not any(box_clip(t, clear) for t in triangles), "Shell or cabin obstructs the aperture"
        aisle = ((0, -.26, .22), (1, SILL+.04, 2.10), (2, DOOR_Z, 2.19))
        assert not any(box_clip(t, aisle) for t in triangles), "Cabin obstructs the passenger aisle"
        assert abs(low[1]) <= epsilon, "Shuttle wheels miss grade"
    elif point.endswith("-door"):
        assert high[0] + DOOR_X < 1.09 + epsilon
        assert low[2] + DOOR_SLIDE >= DOOR_HALF
    elif point.endswith("-shelter"):
        lane = ((0, -2.7, 2.7), (1, .03, 2.2), (2, -.99, -.21))
        assert not any(box_clip(t, lane) for t in triangles), "Obstruction on the shelter approach"
        assert abs(low[1]) <= epsilon, "Shelter supports miss grade"
    return {
        "bounds_min_m": [round(n, 6) for n in low],
        "bounds_max_m": [round(n, 6) for n in high],
        "triangles": len(triangles),
        "embedded_images": len(doc.get("images", [])),
        "sha256": sha256(raw).hexdigest(),
    }


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    receipt = {}
    with TemporaryDirectory(prefix="airport176-") as inputs:
        folder = Path(inputs)
        write_art(folder)
        for part in (shuttle, roof, door, shelter):
            model = part(folder)
            model.write(args.output, configure_scene=configured)
            path = args.output / (model.name + ".glb")
            receipt[path.name] = inspect(path)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(receipt, indent=2)+"\n", encoding="utf-8")


if __name__ == "__main__":
    main()
