"""Build original, floor-origin feed mill equipment for signed one-metre bays.

Operator access faces local -Z. Both stock fixtures support the same rectangle
at Y=.360 m, from X=-.310 to .310 and Z=-.285 to .015, independently of load.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grain158_elevator import smooth_zinc
from build_parlor_seating import circle_part, rounded
from build_workshop157_bench import enamel, finish, mapped


COATINGS = {
    "receiving": (62, 111, 132),
    "hammermill": (155, 85, 50),
    "mixer": (65, 107, 84),
    "loadout": (150, 121, 67),
    "soy-weigher": (118, 120, 79),
    "pellet-press": (72, 91, 106),
}


def textures(folder):
    finish(folder, "feed-zinc", (167, 177, 171), smooth_zinc, .14, 126, 190, 159011)
    for seed, (name, rgb) in enumerate(COATINGS.items(), start=159020):
        finish(folder, name, rgb, enamel, .15, 149, 58, seed)


def drum(m, material, center, axis, rings, segments=16):
    def point(ring, i):
        distance, h, w = ring
        angle = tau * i / segments
        a, u, v = distance, h * cos(angle), w * sin(angle)
        x, y, z = (a, u, v) if axis == 0 else (u, v, a)
        return center[0] + x, center[1] + y, center[2] + z

    for a, b in pairwise(rings):
        for i in range(segments):
            m.quad(material, [point(a, i), point(a, i + 1),
                             point(b, i + 1), point(b, i)])
    for ring, outward in ((rings[0], False), (rings[-1], True)):
        hub = point((ring[0], 0., 0.), 0)
        for i in range(0, segments, 2):
            edge = [point(ring, i + j) for j in range(3)]
            m.quad(material, [hub, *(edge if outward else reversed(edge))])


def hopper(m, material, center, base, mouth, bottom, top):
    x, z = center

    def corners(size, y):
        w, d = (value / 2 for value in size)
        return ((x - w, y, z - d), (x + w, y, z - d),
                (x + w, y, z + d), (x - w, y, z + d))

    lower, upper = corners(base, bottom), corners(mouth, top)
    for i in range(4):
        j = (i + 1) % 4
        m.quad(material, [lower[j], lower[i], upper[i], upper[j]])


def mounts(m, paint, feet, half_height, back=.33):
    for x in (-.365, .365):
        for z in (-.321, back):
            m.box(feet, (x, .017, z), (.12, .034, .12))
            m.box(paint, (x, half_height, z), (.056, half_height * 2, .056))
        m.box(paint, (x, .109, 0.), (.058, .078, .695))
        m.box(paint, (x, half_height * 2 - .027, (back - .321) / 2),
              (.053, .052, back + .321))
    m.box(paint, (0., .115, back), (.754, .063, .056))
    m.box(paint, (0., half_height * 2 - .027, .016), (.758, .050, .074))


def stock_bed(m, steel, dark):
    m.box(dark, (0., .306, -.135), (.737, .051, .344))
    m.box(steel, (0., .345, -.135), (.674, .030, .326))
    for x in (-.352, .352):
        m.box(steel, (x, .375, -.135), (.031, .063, .345))
    m.box(steel, (0., .374, .043), (.677, .052, .034))


def control(m, dark, light, yellow, x, y, z):
    rounded(m, dark, (x, y, z), (.206, .132, .062), .014)
    m.box(light, (x - .022, y + .019, z - .033), (.106, .038, .008))
    m.box(yellow, (x + .052, y + .018, z - .040), (.031, .032, .017))
    for dx in (-.050, -.005, .040):
        m.box(light, (x + dx, y - .033, z - .038), (.020, .015, .012))


def receiving(folder):
    m = Model("feed159-receiving", folder)
    blue = mapped(m, "Indigo service enamel", "receiving", metallic=1.)
    zinc = mapped(m, "Brushed galvanized steel", "feed-zinc", metallic=1.)
    screen = m.material("Dark receiving screen", (.085, .112, .118), .81, .21)
    glass = m.material("Green scale display", (.42, .66, .54), .47)
    yellow = m.material("Warning ochre", (.90, .56, .15), .52, .08)
    mounts(m, blue, screen, .165)
    stock_bed(m, zinc, screen)

    # The mesh back slopes into a low collecting auger behind the sample bed.
    hopper(m, blue, (0., .257), (.32, .17), (.77, .35), .329, .646)
    m.box(screen, (0., .648, .247), (.644, .025, .257))
    for x in (-.379, .379):
        m.box(zinc, (x, .662, .253), (.045, .031, .391))
    for z in (.076, .429):
        m.box(zinc, (0., .661, z), (.770, .031, .041))
    for i in range(11):
        x = -.291 + i * .0582
        m.box(zinc, (x, .663, .246), (.016, .021, .299))
    for z in (.152, .330):
        m.box(zinc, (0., .675, z), (.646, .012, .015))
    drum(m, blue, (0., .330, .284), 0, ((-.417, .064, .064), (.417, .064, .064)), 12)
    for x in (-.401, .401):
        m.box(zinc, (x, .237, .281), (.054, .048, .134))
    m.box(zinc, (.283, .550, .105), (.040, .334, .038))
    control(m, screen, glass, yellow, .282, .734, .073)
    return m


def soy_weigher(folder):
    m = Model("feed159-soy-weigher", folder)
    tan = mapped(m, "Olive-weigh cabinet enamel", "soy-weigher", metallic=1.)
    zinc = mapped(m, "Galvanized meal vessels", "feed-zinc", metallic=1.)
    dark = m.material("Dark mount and lids", (.099, .112, .098), .79, .24)
    window = m.material("Amber meal sight glass", (.58, .45, .24), .47)
    ivory = m.material("Cream indicator", (.69, .74, .64), .58)
    mounts(m, tan, dark, .165)
    stock_bed(m, zinc, dark)
    m.box(tan, (0., .373, .242), (.742, .150, .349))
    m.box(tan, (0., .524, .328), (.716, .225, .124))
    for x in (-.190, .190):
        center = (x, 0., .239)
        circle_part(m, zinc, center, ((.445, .075, .065), (.561, .155, .153),
                                      (.906, .155, .153), (.926, .143, .143)), 16)
        circle_part(m, dark, center, ((.901, .161, .159), (.937, .161, .158),
                                      (.953, .147, .145)), 16)
        m.box(dark, (x, .751, .081), (.066, .197, .020))
        m.box(window, (x, .742, .068), (.036, .139, .010))
        m.box(tan, (x, .966, .246), (.091, .038, .065))
    control(m, dark, ivory, window, 0., .557, .089)
    return m


def motor(m, paint, zinc, dark, center):
    core = ((0., .09, .09), (.035, .12, .12), (.232, .12, .12), (.262, .094, .094))
    drum(m, paint, center, 0, core, 14)
    for x in (.055, .084, .113, .142, .171, .200, .229):
        drum(m, dark, center, 0, ((x, .126, .126), (x + .011, .126, .126)), 14)
    drum(m, zinc, center, 0, ((.255, .091, .091), (.284, .091, .091)), 14)
    x, y, z = center
    m.box(paint, (x + .148, y + .141, z), (.105, .052, .098))


def hammermill(folder):
    m = Model("feed159-hammermill", folder)
    iron = mapped(m, "Oxide hammer chamber enamel", "hammermill", metallic=1.)
    steel = mapped(m, "Galvanized chamber flange", "feed-zinc", metallic=1.)
    dark = m.material("Cast drive and frame", (.106, .122, .120), .79, .31)
    glass = m.material("Blue-grey meter glass", (.44, .62, .64), .45)
    yellow = m.material("Amber control", (.91, .63, .17), .50)
    mounts(m, dark, dark, .215)
    hopper(m, steel, (-.134, -.043), (.222, .214), (.492, .415), .234, .477)
    rounded(m, iron, (-.136, .695, -.044), (.532, .558, .483), .067)
    center = (-.136, .695, 0.)
    drum(m, steel, center, 2, ((-.326, .210, .210), (-.309, .246, .246),
                               (-.268, .246, .246)), 20)
    drum(m, iron, center, 2, ((-.352, .183, .183), (-.329, .214, .214),
                              (-.320, .215, .215)), 20)
    for i in range(8):
        angle = tau * i / 8
        x, y = -.136 + .226 * cos(angle), .695 + .226 * sin(angle)
        drum(m, dark, (x, y, 0.), 2, ((-.320, .012, .012), (-.307, .012, .012)), 6)
    rod(m, dark, (-.268, .671, -.372), (-.008, .671, -.372), .016, .016, 8)
    for x in (-.264, -.012):
        rod(m, dark, (x, .671, -.371), (x, .671, -.325), .016, .016, 8)

    m.box(dark, (.263, .452, .055), (.301, .062, .379))
    motor(m, iron, steel, dark, (.144, .601, .067))
    hopper(m, steel, (-.132, .013), (.223, .197), (.371, .257), .933, 1.146)
    m.box(dark, (-.132, 1.147, .013), (.382, .038, .274))
    m.box(steel, (-.132, 1.173, .013), (.387, .020, .282))
    control(m, dark, glass, yellow, .279, .813, -.156)
    m.box(dark, (.264, .663, -.127), (.048, .231, .043))
    return m


def mixer(folder):
    m = Model("feed159-mixer", folder)
    green = mapped(m, "Green mixer enclosure enamel", "mixer", metallic=1.)
    steel = mapped(m, "Brushed batch vessel steel", "feed-zinc", metallic=1.)
    dark = m.material("Cast frame and clamps", (.107, .122, .110), .77, .19)
    glass = m.material("Green batch display", (.40, .68, .49), .47)
    amber = m.material("Amber gauge field", (.89, .64, .24), .54)
    mounts(m, green, dark, .226)
    hopper(m, steel, (-.100, .033), (.255, .174), (.506, .364), .255, .504)
    center = (0., .697, .032)
    drum(m, steel, center, 0, ((-.422, .204, .187), (-.390, .282, .277),
                              (.142, .282, .277), (.195, .212, .193)), 20)
    for start, end in ((-.404, -.367), (.132, .165)):
        drum(m, green, center, 0, ((start, .286, .284), (end, .286, .284)), 20)
    rounded(m, green, (-.113, .803, -.221), (.508, .206, .097), .025)
    m.box(dark, (-.113, .721, -.281), (.408, .030, .030))
    for x in (-.255, .034):
        m.box(steel, (x, .806, -.286), (.038, .074, .033))
    motor(m, green, steel, dark, (.179, .694, .041))
    m.box(green, (.251, .454, .041), (.354, .059, .248))

    m.box(steel, (-.146, .984, .029), (.382, .046, .317))
    hopper(m, steel, (-.146, .050), (.28, .19), (.361, .242), 1.005, 1.117)
    m.box(green, (-.146, 1.128, .050), (.376, .040, .256))
    m.box(green, (.257, .793, -.197), (.047, .329, .044))
    control(m, dark, glass, amber, .259, .943, -.243)
    return m


def pellet_press(folder):
    m = Model("feed159-pellet-press", folder)
    blue = mapped(m, "Blue-grey die guard enamel", "pellet-press", metallic=1.)
    steel = mapped(m, "Spun pellet press steel", "feed-zinc", metallic=1.)
    dark = m.material("Cast drive and frame", (.085, .101, .104), .79, .23)
    amber = m.material("Amber lever enamel", (.78, .56, .20), .54)
    green = m.material("Olive process display", (.39, .61, .49), .47)
    mounts(m, blue, dark, .225)
    m.box(blue, (0., .414, .003), (.730, .084, .674))
    # The tall ring-die housing provides a separate silhouette from the mill.
    center = (-.115, 0., .034)
    circle_part(m, dark, center, ((.455, .147, .142), (.499, .147, .142)), 20)
    circle_part(m, blue, center, ((.495, .146, .149), (.538, .251, .237),
                                  (.816, .251, .237), (.872, .217, .208)), 20)
    circle_part(m, steel, center, ((.822, .259, .241), (.869, .259, .239),
                                   (.892, .212, .197)), 20)
    drum(m, steel, (-.116, .685, 0.), 2, ((-.259, .122, .134),
                                          (-.232, .154, .149), (-.177, .154, .149)), 16)
    m.box(dark, (-.116, .701, -.282), (.134, .041, .052))
    rod(m, amber, (-.205, .698, -.305), (-.029, .698, -.305), .014, .014, 8)
    m.box(steel, (-.116, .542, -.239), (.213, .067, .153))
    m.box(dark, (-.116, .524, -.318), (.181, .030, .018))

    hopper(m, steel, (-.114, .042), (.142, .145), (.297, .257), .890, 1.133)
    m.box(blue, (-.114, 1.144, .042), (.313, .042, .272))
    motor(m, blue, steel, dark, (.140, .612, .097))
    m.box(dark, (.276, .478, .097), (.296, .049, .245))
    m.box(blue, (.267, .740, -.132), (.047, .455, .046))
    control(m, dark, green, amber, .266, .922, -.172)
    return m


def loadout(folder):
    m = Model("feed159-loadout", folder)
    cream = mapped(m, "Ochre packing frame enamel", "loadout", metallic=1.)
    steel = mapped(m, "Galvanized bag spout", "feed-zinc", metallic=1.)
    dark = m.material("Black load cell and clamps", (.108, .103, .092), .84, .22)
    glass = m.material("Cream weighing display", (.68, .72, .56), .42)
    amber = m.material("Amber packing control", (.88, .64, .23), .52)
    mounts(m, cream, dark, .165)
    stock_bed(m, steel, dark)
    for x in (-.336, .336):
        m.box(cream, (x, .796, .319), (.057, .916, .067))
        m.box(steel, (x, .459, .248), (.039, .205, .153))
    m.box(cream, (0., .954, .306), (.716, .087, .077))
    m.box(cream, (0., 1.227, .267), (.719, .057, .264))
    hopper(m, steel, (-.109, .232), (.165, .138), (.404, .389), .865, 1.287)
    rounded(m, cream, (-.109, 1.341, .235), (.426, .149, .409), .028)
    circle_part(m, steel, (-.109, .846, .154), ((-.088, .072, .069),
                (-.060, .107, .093), (.017, .093, .086), (.040, .086, .078)), 16)
    m.box(dark, (-.109, .771, .159), (.213, .039, .161))
    rod(m, amber, (-.223, .799, .103), (-.302, .768, .049), .015, .018, 8)
    m.box(cream, (.252, .815, .182), (.047, .300, .055))
    control(m, dark, glass, amber, .252, .913, .132)
    return m


def ingredient_bin(folder):
    m = Model("feed159-ingredient-bin", folder)
    zinc = mapped(m, "Galvanized ingredient bin", "feed-zinc", metallic=1.)
    frame = m.material("Blue steel frame", (.224, .319, .350), .69, .34)
    dark = m.material("Rubber foot and gasket", (.090, .108, .105), .83, .15)
    window = m.material("Smoky inspection glass", (.25, .31, .26), .48, .14)
    meal = m.material("Amber level marker", (.72, .54, .25), .65)
    mounts(m, frame, dark, .379)
    centered = (0., .023)
    hopper(m, zinc, centered, (.251, .219), (.748, .665), .341, .751)
    m.box(zinc, (0., 1.108, .023), (.744, .716, .661))
    for y in (.756, 1.260, 1.462):
        m.box(frame, (0., y, .023), (.788, .049, .706))
    rounded(m, zinc, (0., 1.509, .024), (.797, .081, .703), .022)
    m.box(dark, (-.188, 1.119, -.318), (.117, .507, .029))
    m.box(window, (-.188, 1.117, -.337), (.070, .443, .017))
    m.box(meal, (-.188, 1.019, -.349), (.043, .234, .010))
    m.box(frame, (0., .311, .023), (.310, .069, .302))
    rod(m, dark, (.109, .330, -.096), (.252, .330, -.260), .014, .014, 8)
    circle_part(m, zinc, (0., 1.553, .078), ((0., .160, .133),
                (.046, .156, .127), (.062, .127, .107)), 16)
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="feed-mill-finishes-") as temporary:
        folder = Path(temporary)
        textures(folder)
        equipment = (receiving, soy_weigher, hammermill, mixer, pellet_press, loadout, ingredient_bin)
        for build in equipment:
            build(folder).write(output)


if __name__ == "__main__":
    main()
