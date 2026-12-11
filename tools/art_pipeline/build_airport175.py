"""Build the four movable fixtures in the regional airport terminal kit.

Dimensions are metres. Each fixture faces local -Z from its floor origin.
Each wall sign mounts at Z=0, centered about local X=0 and Y=0, and faces -Z.
The carousel's flat slats are at Y=.720. The straight bag lane extends from
X=-2.13 to X=2.13; its center is Z=-.46 on the public side, or Z=.46 opposite.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import cos, pi, sin
from pathlib import Path
from random import Random
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_retail154_sales import stream
from build_transit172 import front_quad
from build_transit173 import label
from build_woodworks import axle


STRAIGHT = 2.14
BELT_Y = .72
NAVY = (24, 47, 60)
IVORY = (248, 237, 210)
AMBER = (222, 160, 71)
WALL_SIGNS = {
    "wordmark": ("PRAIRIE AIR TERMINAL", 4.22, .60),
    "checkin-sign": ("CHECK-IN", 2.30, .30),
    "claim-sign": ("BAGGAGE CLAIM", 2.30, .30),
    "gates-sign": ("GATES", 2.30, .30),
}


def artwork(folder):
    rng = Random(175)
    textures = [
        ("slate", (91, 109, 115), 5),
        ("chalk", (183, 183, 169), 5),
        ("alloy", (149, 154, 149), 4),
        ("rubber", (52, 55, 52), 8),
        ("fabric", (52, 91, 107), 7),
    ]
    for name, tone, spread in textures:
        image = Image.new("RGB", (128, 128))
        pixels = image.load()
        for y in range(128):
            grain = rng.randint(-8, 8) if name == "alloy" else 0
            for x in range(128):
                weave = ((x % 4 == 0) - (y % 4 == 0)) * 6 if name == "fabric" else 0
                variation = rng.randint(-spread, spread) + grain + weave
                pixels[x, y] = tuple(value + variation for value in tone)
        image.save(folder / (name + ".png"))

    stone = Image.new("RGB", (256, 256), (192, 190, 170))
    draw = ImageDraw.Draw(stone)
    colors = [(126, 115, 91), (82, 92, 94), (227, 216, 192), (162, 122, 92)]
    for i in range(1900):
        x, y = rng.randrange(256), rng.randrange(256)
        dx, dy = rng.randrange(1, 5), rng.randrange(1, 4)
        draw.polygon([(x, y), (x + dx, y - 1), (x + dx + 1, y + dy),
                      (x + 1, y + dy + 1)], fill=colors[i % len(colors)])
    stone.save(folder / "stone.png")

    for name, title, subtitle in [
        ("checkin", "CHECK-IN", "TICKETS  +  BAG DROP"),
        ("gate", "GATE SERVICE", "PASSENGER BOARDING"),
        ("claim", "BAGGAGE CLAIM", "KEEP THE BELT EDGE CLEAR"),
    ]:
        image = Image.new("RGB", (512, 156), NAVY)
        draw = ImageDraw.Draw(image)
        draw.rounded_rectangle((6, 6, 505, 149), radius=11, outline=(93, 115, 115), width=3)
        draw.rounded_rectangle((28, 25, 104, 131), radius=8, fill=AMBER)
        if name == "gate":
            draw.polygon([(64, 37), (70, 38), (73, 67), (94, 83), (94, 92), (73, 84),
                          (72, 104), (79, 111), (79, 116), (66, 111), (54, 116),
                          (54, 111), (60, 104), (60, 84), (38, 92), (38, 83),
                          (59, 67), (60, 44)], fill=NAVY)
        else:
            draw.rounded_rectangle((44, 60, 88, 104), radius=5, outline=NAVY, width=5)
            draw.rounded_rectangle((58, 48, 75, 63), radius=4, outline=NAVY, width=4)
            draw.line((56, 67, 56, 97), fill=NAVY, width=3)
            draw.line((77, 67, 77, 97), fill=NAVY, width=3)
        label(draw, title, (128, 56), 44 if name == "checkin" else 37, IVORY, "lm")
        label(draw, subtitle, (128, 108), 23, IVORY, "lm")
        image.resize((512, 256), Image.Resampling.BICUBIC).save(folder / (name + ".png"))

    for name, (title, _, _) in WALL_SIGNS.items():
        main = name == "wordmark"
        width, height = (2048, 256) if main else (1024, 128)
        surface = Image.new("RGB", (width, height), NAVY)
        draw = ImageDraw.Draw(surface)
        border = 14 if main else 6
        draw.rounded_rectangle((border, border, width-border-1, height-border-1),
                               radius=height//16, outline=(104, 126, 127),
                               width=4 if main else 2)
        if main:
            # The horizon mark is drawn into the enamel instead of using an airline logo.
            draw.rounded_rectangle((53, 41, 237, 214), radius=28, fill=AMBER)
            draw.line([(81, 160), (119, 142), (152, 154), (211, 124)], fill=NAVY, width=11)
            draw.line([(84, 180), (129, 172), (161, 182), (211, 152)], fill=NAVY, width=9)
            draw.line([(89, 135), (165, 80), (206, 83)], fill=NAVY, width=11)
            draw.line((281, 48, 281, 206), fill=AMBER, width=9)
            label(draw, title, (335, 128), 137, IVORY, "lm")
        else:
            draw.rounded_rectangle((24, 27, 38, 102), radius=6, fill=AMBER)
            label(draw, title, (73, 64), 70, IVORY, "lm")
        surface.save(folder / (name + ".png"))


def mapped(model, name, texture, roughness, metal=0, factor=(1, 1, 1)):
    return model.material(name, factor, roughness, metal, base=texture + ".png")


def counter(folder):
    m = Model("airport175-checkin", folder)
    case = mapped(m, "Charcoal blue powdercoat", "slate", .74, .18)
    infill = mapped(m, "Warm enamel counter panels", "chalk", .72, .08)
    top = mapped(m, "Ivory aggregate composite work surface", "stone", .52)
    silver = mapped(m, "Honed alloy scale edging and feet", "alloy", .48, .54)
    rubber = mapped(m, "Textured scale deck", "rubber", .88)
    sign = mapped(m, "Counter identity enamel panel", "checkin", .60)
    joints = m.material("Graphite seals and drawers", (.058, .076, .084), .73)
    screen = m.material("Sleeping terminal display", (.044, .106, .116), .31)
    keys = m.material("Ivory function and dark keys", (.56, .55, .48), .76)

    m.box(joints, (-.258, .037, .065), (1.280, .074, .492))
    round_corners(m, case, (-.258, .420, .072), (1.300, .700, .526), .050)
    for x in (-.853, .365):
        m.box(case, (x, .443, -.191), (.080, .653, .096))
        m.box(silver, (x, .029, -.185), (.094, .058, .126))
    round_corners(m, infill, (-.263, .416, -.209), (1.126, .610, .073), .028)
    round_corners(m, top, (-.262, .766, -.007), (1.36, .056, .694), .062)
    round_corners(m, top, (-.557, .972, -.186), (.753, .049, .316), .035)
    round_corners(m, case, (-.558, .869, -.186), (.680, .180, .271), .021)
    front_quad(m, sign, -.323, -.870, -.244, .823, .953)
    for x in (-.786, -.459, -.132, .196):
        m.box(joints, (x, .449, .337), (.294, .552, .012))
        m.box(infill, (x, .453, .345), (.276, .526, .013))
        m.box(silver, (x, .643, .354), (.142, .025, .010))
    for x in (.861, .500):
        m.box(case, (x, .041, -.014), (.074, .082, .574))
    round_corners(m, silver, (.683, .076, -.013), (.496, .064, .624), .045)
    round_corners(m, rubber, (.683, .117, -.013), (.451, .025, .572), .024)
    m.box(case, (.648, .464, .228), (.09, .704, .098))
    round_corners(m, joints, (.648, .826, .214), (.258, .161, .139), .021)
    front_quad(m, screen, .143, .544, .738, .786, .869)
    for x in (-.475, -.410, -.345, -.280):
        m.box(keys, (x, .805, .095), (.037, .012, .042))
    round_corners(m, joints, (.040, .831, .192), (.225, .072, .264), .022)
    m.box(silver, (.040, .879, .111), (.152, .049, .036))
    m.box(joints, (.362, .830, -.223), (.102, .087, .110))
    m.box(screen, (.362, .877, -.233), (.070, .012, .072))
    return m


def rim_points(radius, y):
    output = []
    for extent, start in [(STRAIGHT, pi / 2), (-STRAIGHT, -pi / 2)]:
        for i in range(25):
            angle = start - i * pi / 24
            output.append((extent + radius * cos(angle), y, radius * sin(angle)))
    return output


def carousel_wall(m, mat, low, high):
    for index in range(len(low)):
        right = (index + 1) % len(low)
        m.quad(mat, (low[index], low[right], high[right], high[index]),
               uv=(0, 0, .2 if index not in (24, 49) else 1, 1))


def carousel_rim(m, mat, outer, inner):
    for index in range(len(outer)):
        right = (index + 1) % len(outer)
        m.quad(mat, (outer[index], outer[right], inner[right], inner[index]),
               uv=(0, 0, .3 if index not in (24, 49) else 1, .35))


def carousel(folder):
    m = Model("airport175-carousel", folder)
    alloy = mapped(m, "Directional satin stainless skirt", "alloy", .46, .61)
    bumper = mapped(m, "Black rubber edge protection", "rubber", .93)
    matte = mapped(m, "Midnight shell panels", "slate", .67, .19)
    belt = mapped(m, "Oil-resistant knurled rubber slats", "rubber", .87, factor=(.73, .80, .80))
    slat_rim = m.material("Shadowed metal slat seams", (.024, .034, .036), .78, .16)
    stone = mapped(m, "Cleanable aggregate center deck", "stone", .51)
    enamel = m.material("Belt-edge amber marker", (.76, .388, .072), .52, .12)
    sign = mapped(m, "Baggage claim notice", "claim", .65)

    carousel_wall(m, matte, rim_points(.582, .032), rim_points(.612, .16))
    carousel_wall(m, matte, rim_points(.612, .16), rim_points(.612, .48))
    carousel_wall(m, alloy, rim_points(.612, .48), rim_points(.660, .603))
    carousel_wall(m, alloy, rim_points(.660, .603), rim_points(.660, .681))
    carousel_wall(m, bumper, rim_points(.660, .681), rim_points(.660, .738))
    carousel_rim(m, alloy, rim_points(.660, .738), rim_points(.622, .721))
    carousel_rim(m, slat_rim, rim_points(.624, .711), rim_points(.278, .711))

    # Flat, replaceable slats are surfaced separately from the surrounding lip.
    for index in range(31):
        width = 2 * STRAIGHT / 31
        x = width * (index - 15)
        for z in (-.451, .451):
            m.box(belt, (x, .7165, z), (width - .0028, .007, .337))
    for x, angle0 in [(STRAIGHT, pi / 2), (-STRAIGHT, -pi / 2)]:
        for index in range(24):
            a, b = [angle0 - (t * pi / 24) for t in (index + .008, index + .992)]
            def at(radius, angle):
                return (x + radius * cos(angle), BELT_Y, radius * sin(angle))
            m.quad(belt, (at(.621, a), at(.621, b), at(.282, b), at(.282, a)))
    carousel_wall(m, alloy, rim_points(.282, .714), rim_points(.272, .751))
    carousel_rim(m, stone, rim_points(.272, .751), rim_points(.065, .751))
    m.box(stone, (0, .7276, 0), (2 * STRAIGHT, .048, .135))
    for x in (-STRAIGHT, STRAIGHT):
        round_corners(m, stone, (x, .7279, 0), (.127, .048, .134), .019)

    for x in (-2.05, -1.13, -.20, .72, 1.65):
        for z in (-.623, .623):
            m.box(alloy, (x, .409, z), (.037, .278, .028))
            m.box(matte, (x + .10, .393, z), (.146, .039, .026))
    for x in (-1.95, 1.95):
        front_quad(m, enamel, -.661, x - .078, x + .078, .644, .669)
    m.box(matte, (0, .586, -.635), (.897, .228, .050))
    front_quad(m, sign, -.661, -.437, .437, .484, .688)
    for x in (-1.67, 1.67):
        for z in (-.28, .28):
            m.box(bumper, (x, .022, z), (.22, .044, .18))
    return m


def bench(folder):
    m = Model("airport175-bench", folder)
    frame = mapped(m, "Blue-grey baked frame enamel", "slate", .64, .17)
    textile = mapped(m, "Blue weave flame-retardant upholstery", "fabric", .85)
    thread = m.material("Thread and piped fabric edge", (.049, .105, .13), .86)
    silver = mapped(m, "Satin steel armrests and fittings", "alloy", .46, .59)
    dark = mapped(m, "Charcoal rubber contact shoes", "rubber", .90)
    palm = mapped(m, "Warm molded polyurethane grip", "chalk", .83)
    m.box(frame, (0, .357, .023), (1.783, .094, .120))
    for x in (-.568, .568):
        round_corners(m, dark, (x, .018, -.006), (.219, .036, .605), .047)
        round_corners(m, silver, (x, .060, .008), (.176, .067, .546), .041)
        for z in (-.191, .192):
            rod(m, frame, (x, .075, z), (x, .338, .022), .038, .042, 12)
            m.box(silver, (x + .058, .039, z), (.034, .034, .033))
    for x in (-.573, 0., .573):
        round_corners(m, frame, (x, .435, -.060), (.503, .083, .462), .057)
        round_corners(m, textile, (x, .492, -.066), (.475, .079, .418), .059)
        round_corners(m, thread, (x, .476, -.067), (.481, .027, .426), .058)
        for side in (-1, 1):
            rod(m, frame, (x + side * .217, .412, .175),
                (x + side * .207, .846, .247), .026, .029, 10)
        round_corners(m, frame, (x, .757, .237), (.498, .398, .113), .038)
        round_corners(m, textile, (x, .763, .167), (.468, .359, .078), .036)
        round_corners(m, silver, (x, .938, .245), (.433, .039, .081), .036)
    for x in (-.865, -.286, .286, .865):
        for z in (-.181, .116):
            rod(m, silver, (x, .398, .075), (x, .676, z), .024, .021, 10)
        round_corners(m, palm, (x, .683, -.029), (.068, .047, .405), .028)
    return m


def gate(folder):
    m = Model("airport175-gate", folder)
    case = mapped(m, "Blue-grey powdercoated gate pedestal", "slate", .69, .21)
    top = mapped(m, "Aggregate service worktop", "stone", .53)
    trim = mapped(m, "Satin formed trim", "alloy", .53, .48)
    dark = mapped(m, "Protective bump strip", "rubber", .89)
    plaque = mapped(m, "Boarding identity and arrow graphic", "gate", .52)
    amber = m.material("Amber status enclosure", (.77, .431, .111), .65, .08)
    screen = m.material("Recessed ticket display glass", (.056, .157, .171), .33)
    round_corners(m, dark, (0, .025, 0), (1.117, .050, .516), .069)
    round_corners(m, trim, (0, .073, 0), (1.073, .047, .478), .057)
    round_corners(m, case, (-.081, .507, .014), (.925, .848, .405), .033)
    for x in (-.447, .308):
        m.box(trim, (x, .518, -.198), (.032, .805, .029))
    round_corners(m, trim, (-.075, .599, -.215), (.770, .259, .036), .012)
    front_quad(m, plaque, -.234, -.436, .286, .486, .714)
    round_corners(m, top, (-.006, .969, -.008), (1.108, .075, .498), .054)
    round_corners(m, dark, (.294, 1.030, -.062), (.292, .065, .259), .025)
    m.box(screen, (.294, 1.067, -.079), (.242, .014, .157))
    m.box(amber, (.367, 1.073, -.095), (.038, .016, .029))
    round_corners(m, dark, (-.238, 1.037, .108), (.271, .061, .182), .024)
    m.box(trim, (-.238, 1.071, .074), (.209, .007, .024))
    m.box(trim, (-.467, .411, .221), (.088, .614, .039))
    m.box(trim, (.325, .414, .221), (.356, .048, .030))
    return m


FUSELAGE = (
    (-7.75, 2.12, .06, .07), (-7.40, 2.07, .46, .36),
    (-6.86, 2.10, .75, .69), (-6.30, 2.17, .92, .90),
    (-5.50, 2.14, 1.02, 1.02), (-4.34, 2.10, 1.05, 1.04),
    (3.89, 2.10, 1.05, 1.04), (4.58, 2.12, 1.00, 1.00),
    (5.36, 2.19, .84, .82), (6.19, 2.24, .60, .61),
    (7.13, 2.34, .29, .32), (7.75, 2.46, .040, .055),
)


def tube(m, material, sections, position, sides):
    rings = [[position(row, 2 * pi * i / sides) for i in range(sides)] for row in sections]
    for zone, (fore, aft) in enumerate(zip(rings, rings[1:])):
        for i in range(sides):
            following = (i + 1) % sides
            m.quad(material(zone, i), (fore[i], fore[following], aft[following], aft[i]))


def body_height(z, y):
    for first, second in zip(FUSELAGE, FUSELAGE[1:]):
        if first[0] <= z <= second[0]:
            t = (z - first[0]) / (second[0] - first[0])
            cy, rx, ry = [a + (b - a) * t for a, b in zip(first[1:], second[1:])]
            return rx * max(.001, 1. - ((y - cy) / ry) ** 2) ** .5
    raise ValueError(f"Outside fuselage datum {z}")


def body_panel(m, material, side, outline, offset=.008):
    a, b, c, d = outline
    height = max(y for _, y in outline) - min(y for _, y in outline)
    reach = max(z for z, _ in outline) - min(z for z, _ in outline)
    rows, columns = max(1, round(height / .17)), max(1, round(reach / .20))

    def point(u, v):
        z, y = ((1-v)*(first+(second-first)*u) + v*(fourth+(third-fourth)*u)
                for first, second, third, fourth in zip(a, b, c, d))
        return (side * (body_height(z, y) + offset), y, z)

    for j in range(rows):
        for i in range(columns):
            u0, u1 = i/columns, (i+1)/columns
            v0, v1 = j/rows, (j+1)/rows
            surface = (point(u0, v0), point(u1, v0), point(u1, v1), point(u0, v1))
            m.quad(material, surface if side < 0 else surface[::-1], uv=(u0, v0, u1, v1))


def body_rect(m, material, side, z0, z1, y0, y1, offset=.008, corner=.055):
    body_panel(m, material, side, [(z0 + corner, y0), (z1 - corner, y0),
                                  (z1 - corner, y1), (z0 + corner, y1)], offset)
    body_panel(m, material, side, [(z0, y0 + corner), (z0 + corner, y0),
                                  (z0 + corner, y1), (z0, y1 - corner)], offset)
    body_panel(m, material, side, [(z1 - corner, y0), (z1, y0 + corner),
                                  (z1, y1 - corner), (z1 - corner, y1)], offset)


def lifting_surface(m, side, upper, lower, controls, sections):
    def profile(section):
        x, y, lead, trail, thickness = section
        chord = trail - lead
        return [(side * x, y + thickness * lift, lead + chord * along)
                for along, lift in ((0, 0), (.11, .33), (.35, .50), (.72, .28),
                                    (1, 0), (.73, -.09), (.30, -.22), (.09, -.16))]

    for root, tip in zip(sections, sections[1:]):
        inner, outer = profile(root), profile(tip)
        for i in range(len(inner)):
            j = (i + 1) % len(inner)
            face = (inner[i], inner[j], outer[j], outer[i])
            finish = controls if i == 3 else upper if i < 3 else lower
            m.quad(finish, face if side > 0 else face[::-1])
    tip = profile(sections[-1])
    for corners in ((0, 1, 6, 7), (1, 2, 5, 6), (2, 3, 4, 5)):
        face = tuple(tip[i] for i in corners)
        m.quad(upper, face if side < 0 else face[::-1])


def tail_fin(m, paint, stripe):
    rows = ((2.93, 3.83, 7.14, .226), (3.46, 4.49, 7.09, .166),
            (4.10, 5.01, 6.98, .111), (4.80, 5.63, 6.82, .058),
            (4.96, 5.89, 6.69, .042))
    for course, (low, high) in enumerate(zip(rows, rows[1:])):
        yl, al, bl, xl = low
        yh, ah, bh, xh = high
        finish = stripe if course in (2, 3) else paint
        for side in (-1, 1):
            surface = [(side * xl, yl, al), (side * xl, yl, bl),
                       (side * xh, yh, bh), (side * xh, yh, ah)]
            m.quad(finish, surface if side < 0 else surface[::-1])
        m.quad(finish, ((-xl, yl, al), (xl, yl, al), (xh, yh, ah), (-xh, yh, ah))[::-1])
        m.quad(finish, ((xl, yl, bl), (-xl, yl, bl), (-xh, yh, bh), (xh, yh, bh))[::-1])
    y, leading, trailing, width = rows[-1]
    m.quad(stripe, ((-width, y, trailing), (width, y, trailing),
                   (width, y, leading), (-width, y, leading)))


def propeller(m, finish, tip, x, y, z):
    for blade in range(4):
        direction = blade*pi/2 + .32

        def at(radius, chord, pitch):
            return (x + radius*cos(direction) - chord*sin(direction),
                    y + radius*sin(direction) + chord*cos(direction), z + pitch)

        for mat, inner, outer, width0, width1 in (
                (finish, .12, .97, .076, .127), (tip, .97, 1.16, .127, .081)):
            points = (at(inner, -width0, -.014), at(outer, -width1, -.037),
                      at(outer, width1, .035), at(inner, width0, .015))
            m.quad(mat, points)
            m.quad(mat, tuple((a, b, c + .008) for a, b, c in points[::-1]))


def aircraft(folder):
    m = Model("airport175-commuter-aircraft", folder)
    ivory = mapped(m, "Original warm pearl aircraft enamel", "chalk", .38, .21,
                   factor=(1.0, .96, .90))
    belly = mapped(m, "Grey polyurethane belly and wing undersides", "alloy", .51, .22)
    controls = mapped(m, "Darker replaceable control-surface enamel", "chalk", .46, .16,
                      factor=(.85, .88, .87))
    stripe = m.material("Original midnight-blue fuselage stripe", (.033, .107, .149), .42, .14)
    glass = m.material("Dark blue shaded cabin glazing", (.021, .083, .110), .24, .32)
    gasket = m.material("Graphite glazing gaskets and intake trim", (.027, .039, .042), .49)
    silver = mapped(m, "Satin mechanical alloy", "alloy", .41, .61)
    tyre = mapped(m, "Rubber tyre", "rubber", .92)
    tip = m.material("Muted amber propeller warning tips", (.72, .42, .079), .61)
    red = m.material("Red left navigation lens", (.52, .039, .027), .45)
    green = m.material("Green right navigation lens", (.039, .36, .22), .43)
    m.materials[red]["emissiveFactor"] = [.34, .021, .010]
    m.materials[green]["emissiveFactor"] = [.014, .32, .08]
    white = m.material("Rear navigation lens", (.74, .74, .64), .42)
    m.materials[white]["emissiveFactor"] = [.26, .25, .22]

    def body_paint(_, section):
        if section in (0, 15):
            return stripe
        return belly if 17 <= section <= 30 else ivory

    def body_point(row, angle):
        z, height, width, depth = row
        return (width * cos(angle), height + depth * sin(angle), z)

    tube(m, body_paint, FUSELAGE, body_point, 32)
    axle(m, ivory, (0., 2.12, -7.744), 2, .012, .072, 20)
    for side in (-1, 1):
        for z in (-3.81, -2.99, -2.17, -1.35, -.53, .29, 1.11, 1.93, 2.75):
            body_rect(m, gasket, side, z-.190, z+.190, 2.396, 2.737, offset=.027)
            body_rect(m, glass, side, z-.166, z+.166, 2.420, 2.714, offset=.030)
        for outline in (
                [(-6.61, 2.216), (-6.30, 2.362), (-6.12, 2.844), (-6.35, 2.773)],
                [(-6.28, 2.362), (-5.82, 2.409), (-5.76, 2.897), (-6.10, 2.849)],
                [(-5.78, 2.411), (-5.23, 2.439), (-5.20, 2.865), (-5.72, 2.896)]):
            body_panel(m, glass, side, outline, .041)
        body_rect(m, gasket, side, 3.065, 4.035, 1.44, 2.806, offset=.019, corner=.087)
        body_rect(m, ivory, side, 3.087, 4.013, 1.463, 2.786, offset=.023, corner=.074)
        body_rect(m, gasket, side, 3.369, 3.729, 2.422, 2.732, offset=.037)
        body_rect(m, glass, side, 3.392, 3.706, 2.447, 2.707, offset=.040)
        body_rect(m, stripe, side, 3.135, 3.283, 1.796, 1.848, offset=.040, corner=.013)
        body_panel(m, silver, side, [(3.08, 1.438), (4.02, 1.438), (4.02, 1.460),
                                    (3.08, 1.460)], .041)
        lifting_surface(m, side, ivory, belly, controls,
                        [(.88, 2.933, -2.60, 1.41, .53), (2.67, 3.021, -2.57, 1.30, .46),
                         (6.62, 3.104, -1.91, .83, .26), (8.65, 3.261, -1.56, .346, .157),
                         (8.80, 3.313, -1.47, .154, .095)])
        lifting_surface(m, side, ivory, belly, controls,
                        [(.020, 4.527, 5.38, 7.19, .254), (1.85, 4.541, 5.53, 7.24, .182),
                         (3.28, 4.652, 6.03, 7.19, .093)])
        round_corners(m, red if side < 0 else green, (side * 8.73, 3.351, -1.42),
                      (.113, .076, .195), .045)
        round_corners(m, white, (side * 8.72, 3.336, .121), (.102, .064, .110), .037)
        for x, z, y in ((side * 1.48, .76, .855), (side * 1.46, .99, .855)):
            rod(m, silver, (side * .831, 1.681, z+.176), (x, y-.55, z), .041, .041, 12)
        rod(m, stripe, (side * 1.12, 1.286, .695), (side * 1.43, .377, .759),
            .085, .069, 16)
        for x in (side * 1.425, side * 1.687):
            axle(m, tyre, (x, .331, .760), 0, .184, .331, 24)
            axle(m, silver, (x, .331, .760), 0, .191, .171, 16)

        def nacelle(row, angle):
            z, radius = row
            return (side*2.91 + radius*cos(angle), 2.845 + radius*.91*sin(angle), z)

        def nacelle_paint(segment, _):
            return silver if segment == 1 else ivory if segment in (2, 3) else stripe

        tube(m, nacelle_paint,
             [(-3.42, .032), (-3.21, .22), (-2.95, .43), (-2.59, .52),
              (-1.22, .45), (-.41, .282), (-.02, .089)], nacelle, 24)
        propeller(m, gasket, tip, side*2.91, 2.845, -3.119)
        rod(m, silver, (side * 3.296, 2.634, -1.795), (side * 3.284, 2.579, -1.190),
            .089, .070, 16)
        round_corners(m, gasket, (side * 2.921, 2.499, -2.250), (.355, .052, .379), .053)

    for x in (-.12, .12):
        axle(m, tyre, (x, .225, -5.23), 0, .116, .225, 16)
        axle(m, silver, (x, .225, -5.23), 0, .121, .113, 12)
    rod(m, silver, (0., .24, -5.23), (0., 1.397, -5.30), .051, .048, 14)
    rod(m, stripe, (0., .636, -5.265), (0., 1.445, -5.62), .069, .038, 14)
    tail_fin(m, ivory, stripe)
    round_corners(m, white, (0, 2.459, 7.744), (.065, .056, .012), .005)
    return m


def wall_sign(folder, name):
    _, width, height = WALL_SIGNS[name]
    m = Model("airport175-" + name, folder)
    trim = mapped(m, "Enamelled alloy sign frame", "alloy", .55, .34)
    shell = mapped(m, "Painted backing for the sign recess", "slate", .69, .06)
    screen = mapped(m, "Silk-screened terminal lettering", name, .58)
    m.materials[screen]["emissiveTexture"] = m.materials[screen]["pbrMetallicRoughness"]["baseColorTexture"]
    m.materials[screen]["emissiveFactor"] = [.19, .19, .16]
    round_corners(m, shell, (0., 0., -.019), (width-.016, height-.013, .038), .013)
    round_corners(m, trim, (0., 0., -.036), (width, height, .021), .008)
    round_corners(m, shell, (0., 0., -.048), (width-.034, height-.031, .009), .003)
    front_quad(m, screen, -.0535, -.5*width+.021, .5*width-.021,
               -.5*height+.019, .5*height-.019)
    return m


LIMITS = {
    "checkin": (.950, 1.000, .360),
    "carousel": (2.804, .752, .665),
    "bench": (.950, .975, .360),
    "gate": (.560, 1.090, .260),
    "commuter-aircraft": (8.81, 4.97, 7.76),
}


def configure(doc):
    doc["asset"]["generator"] = "Survival Lab regional airport terminal kit"


def measure(path):
    raw = path.read_bytes()
    assert unpack_from("<4sII", raw) == (b"glTF", 2, len(raw))
    size, kind = unpack_from("<I4s", raw, 12)
    assert kind == b"JSON"
    doc, binary = json.loads(raw[20:20+size]), raw[28+size:]
    images = doc["images"]
    assert images and all("uri" not in image for image in images)
    points, triangles = [], 0
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            rows = stream(doc, binary, primitive["attributes"]["POSITION"], "<3f")
            points.extend(rows)
            triangles += doc["accessors"][primitive["indices"]]["count"] // 3
    minimum = list(map(min, zip(*points)))
    maximum = list(map(max, zip(*points)))
    name = path.stem.removeprefix("airport175-")
    interfaces = {}
    if name in WALL_SIGNS:
        title, width, height = WALL_SIGNS[name]
        assert maximum[2] == 0. and abs(minimum[2] + .0535) < .00001
        assert abs(maximum[0]-width/2) < .00001 and abs(minimum[0]+width/2) < .00001
        assert abs(maximum[1]-height/2) < .00001 and abs(minimum[1]+height/2) < .00001
        interfaces["mounting_plane_z_m"] = 0.
        interfaces["legend"] = title
    else:
        half_width, height, half_depth = LIMITS[name]
        assert minimum[1] == 0.
        assert -half_width-.0001 <= minimum[0] and maximum[0] <= half_width+.0001
        assert maximum[1] <= height+.0001
        assert -half_depth-.0001 <= minimum[2] and maximum[2] <= half_depth+.0001
    if name == "carousel":
        slats = [(x, y, z) for (x, y, z) in points if abs(y-BELT_Y) < .00002]
        assert any(x < -STRAIGHT+.002 for x, _, _ in slats)
        assert any(x > STRAIGHT-.002 for x, _, _ in slats)
        assert all(any(abs(z-side*.6195) < .00001 for _, _, z in slats) for side in (-1, 1))
        interfaces["flat_support_m"] = {"height": BELT_Y, "along": [-2.13, 2.13],
                                         "lane_center_z": [-.46, .46]}
    if name == "commuter-aircraft":
        # Enough feet/wheels touch the apron and the painted sill aligns with
        # the landing contact used by staged ground equipment.
        assert sum(abs(y) < .00002 for _, y, _ in points) >= 6
        lower_edge_x = -(body_height(3.55, 1.44) + .041)
        interfaces["port_door"] = {"x": round(lower_edge_x, 4), "y": 1.44, "z": 3.55}
        assert any(abs(y - 1.438) < .00002 and x < -.82 and 3.06 < z < 4.04
                   for x, y, z in points)
    return {
        "min_m": [round(value, 5) for value in minimum],
        "max_m": [round(value, 5) for value in maximum],
        "triangles": triangles,
        "embedded_images": len(images),
        "sha256": sha256(raw).hexdigest(),
        **interfaces,
    }


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    receipt = {}
    with TemporaryDirectory(prefix="airport175-") as staging:
        folder = Path(staging)
        artwork(folder)
        fixtures = [build(folder) for build in (counter, carousel, bench, gate, aircraft)]
        signs = [wall_sign(folder, name) for name in WALL_SIGNS]
        for model in fixtures + signs:
            model.write(args.output, configure_scene=configure)
            path = args.output / (model.name + ".glb")
            receipt[path.name] = measure(path)
    if args.audit:
        args.audit.parent.mkdir(exist_ok=True, parents=True)
        args.audit.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
