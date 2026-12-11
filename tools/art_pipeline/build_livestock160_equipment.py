"""Build original floor-origin swine fixtures and two named barn finishes.

One-metre fixtures face local -Z. The feeder tray is near Y=.15 and the
water bowl near Y=.30. The optional auger runs along local X, end to end.
"""

from argparse import ArgumentParser
from math import cos, sin, tau
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_feed159_equipment import drum, hopper
from build_gallery_fittings import rod
from build_grain158_elevator import smooth_zinc
from build_parlor_seating import circle_part
from build_workshop157_bench import enamel, finish, mapped


def siding(x, y):
    u, v = tau * x / 256, tau * y / 128
    ribs = .66 * cos(5 * u) + .24 * cos(10 * u)
    dust = .26 * sin(2 * u + 3 * v) * cos(9 * u - 4 * v)
    flakes = .17 * cos(19 * u + 6 * v) * sin(7 * u + 5 * v)
    return ribs + .19 * cos(7 * u + .3 * cos(v)) + dust + flakes


def roof(x, y):
    u, v = tau * x / 256, tau * y / 128
    rib = (cos(2 * u) * .5 + .5) ** 10
    runoff = .21 * cos(11 * u + sin(2 * v)) + .19 * cos(7 * u - 3 * v)
    return .88 * rib + runoff + .17 * sin(3 * u + 2 * v)


def textures(folder):
    finish(folder, "barn-siding", (150, 82, 69), siding, 1.17, 191, 49, 160033)
    finish(folder, "barn-roof", (175, 171, 155), roof, 1.08, 188, 75, 160034)
    finish(folder, "hog-zinc", (166, 174, 168), smooth_zinc, .16, 137, 177, 160035)
    finish(folder, "hog-teal", (67, 114, 109), enamel, .17, 149, 47, 160036)


def stock_hopper(folder):
    m = Model("livestock160-bulk-hopper", folder)
    zinc = mapped(m, "Spun galvanized bin", "hog-zinc", metallic=1.)
    paint = mapped(m, "Faded teal bracing", "hog-teal", metallic=1.)
    grey = m.material("Cast metal drive", (.20, .245, .224), .81, .28)
    dark = m.material("Weathered concrete footing", (.255, .261, .224), .93)
    amber = m.material("Orange shutoff lever", (.75, .39, .12), .61)
    m.box(dark, (0., .064, 0.), (.918, .128, .886))
    for x in (-.317, .317):
        for z in (-.315, .315):
            m.box(grey, (x, .135, z), (.120, .026, .122))
            m.box(paint, (x, .708, z), (.063, 1.144, .063))
        m.box(paint, (x, 1.018, 0.), (.060, .069, .686))
        rod(m, zinc, (x, .393, -.313), (x, .922, .311), .020, .020, 7)
    for z in (-.311, .311):
        m.box(paint, (0., 1.022, z), (.688, .058, .067))
    body = ((.420, .101, .104), (.492, .133, .129), (1.251, .411, .411),
            (1.330, .436, .434), (2.458, .436, .434), (2.515, .420, .420),
            (2.692, .148, .148), (2.727, .093, .093))
    circle_part(m, zinc, (0., 0., 0.), body, 26)
    for y in (1.326, 1.692, 2.050, 2.441):
        circle_part(m, zinc, (0., 0., 0.), ((y - .021, .438, .438),
                    (y + .021, .444, .444)), 26)
    circle_part(m, paint, (0., 0., 0.), ((2.712, .114, .112), (2.759, .122, .117),
                (2.779, .099, .095)), 18)
    m.box(grey, (0., .365, 0.), (.304, .190, .314))
    drum(m, zinc, (0., .352, 0.), 2, ((.100, .096, .096), (.202, .087, .087),
                                      (.420, .087, .087), (.446, .108, .105)), 14)
    m.box(paint, (.234, .365, -.038), (.212, .185, .189))
    rod(m, amber, (.171, .568, -.062), (.360, .597, -.062), .022, .016, 8)
    for x in (-.111, .111):
        rod(m, paint, (x, .503, -.422), (x, 2.580, -.422), .017, .017, 6)
    for i in range(8):
        y = .541 + i * .269
        rod(m, zinc, (-.113, y, -.422), (.113, y, -.422), .013, .013, 6)
    return m


def feeder(folder):
    m = Model("livestock160-pen-feeder", folder)
    zinc = mapped(m, "Brushed trough and hopper", "hog-zinc", metallic=1.)
    teal = mapped(m, "Teal feed adjustment frame", "hog-teal", metallic=1.)
    dark = m.material("Footing and trough shadow", (.142, .161, .148), .83, .21)
    tan = m.material("Amber gate lever", (.69, .441, .102), .57)
    m.box(dark, (0., .033, .045), (.820, .066, .728))
    for x in (-.353, .353):
        m.box(teal, (x, .409, .282), (.056, .720, .070))
    hopper(m, zinc, (0., .210), (.497, .135), (.734, .388), .295, .722)
    m.box(teal, (0., .740, .210), (.773, .051, .431))
    m.box(zinc, (0., .783, .210), (.700, .041, .398))
    m.box(dark, (0., .254, .198), (.510, .089, .163))
    # Flat ration surface is X +/- .310, Z -.334 to -.136, Y=.144.
    m.box(zinc, (0., .127, -.231), (.662, .034, .221))
    m.box(zinc, (0., .182, -.363), (.757, .091, .048))
    m.box(zinc, (0., .209, -.104), (.757, .132, .048))
    for x in (-.363, .363):
        m.box(zinc, (x, .182, -.237), (.053, .091, .291))
    rod(m, tan, (.352, .369, -.050), (.393, .334, -.133), .017, .017, 8)
    return m


def drinker(folder):
    m = Model("livestock160-pen-drinker", folder)
    zinc = mapped(m, "Spun water cup", "hog-zinc", metallic=1.)
    teal = mapped(m, "Teal isolation column", "hog-teal", metallic=1.)
    dark = m.material("Valve base and isolation gasket", (.118, .153, .151), .77, .18)
    water = m.material("Still water in the cup", (.20, .37, .37), .26, .17)
    blue = m.material("Blue line marker", (.102, .403, .64), .53, .11)
    m.box(dark, (0., .035, .175), (.405, .070, .385))
    m.box(teal, (0., .409, .183), (.140, .742, .143))
    m.box(zinc, (0., .169, .047), (.141, .059, .282))
    center = (0., 0., -.220)
    circle_part(m, zinc, center, ((.136, .111, .108), (.150, .128, .121)), 24)

    def rim(angle, y, x, z):
        return x * cos(angle), y, z * sin(angle) - .220

    # The trough is open, with separate outer and inner sides and a rolled rim.
    sides = ((.150, .128, .121), (.185, .177, .166),
             (.299, .234, .198), (.331, .248, .213))
    for i in range(24):
        angle0, angle1 = tau * i / 24, tau * (i + 1) / 24
        for low, high in zip(sides, sides[1:]):
            m.quad(zinc, [rim(angle0, *low), rim(angle0, *high),
                         rim(angle1, *high), rim(angle1, *low)])
        m.quad(zinc, [rim(angle0, .294, .210, .169), rim(angle1, .294, .210, .169),
                     rim(angle1, .329, .232, .196), rim(angle0, .329, .232, .196)])
        m.quad(zinc, [rim(angle0, .329, .232, .196), rim(angle1, .329, .232, .196),
                     rim(angle1, .333, .248, .213), rim(angle0, .333, .248, .213)])
    circle_part(m, water, center, ((.302, .212, .172), (.303, .214, .173)), 24)
    rod(m, zinc, (0., .776, .107), (0., .767, -.050), .027, .027, 9)
    rod(m, zinc, (0., .769, -.050), (0., .500, -.050), .027, .021, 9)
    rod(m, blue, (-.087, .669, -.051), (.087, .669, -.051), .018, .018, 8)
    rod(m, zinc, (0., .503, -.050), (0., .438, -.134), .028, .014, 9)
    return m


def auger(folder):
    m = Model("livestock160-auger", folder)
    zinc = mapped(m, "Zinc enclosed feed screw", "hog-zinc", metallic=1.)
    dark = m.material("Bolt seam and hanger", (.182, .235, .222), .72, .35)
    rings = ((-.5, .078, .078), (-.483, .089, .087), (.483, .089, .087), (.5, .078, .078))
    drum(m, zinc, (0., .102, 0.), 0, rings, 14)
    for a in (-.391, .391):
        drum(m, dark, (0., .102, 0.), 0, ((a - .018, .102, .100),
                                           (a + .018, .102, .100)), 14)
        m.box(zinc, (a, .028, 0.), (.061, .056, .231))
    return m


def barn_finishes(folder):
    m = Model("livestock160-barn-finishes", folder)
    wall = mapped(m, "Faded red ribbed barn siding", "barn-siding", metallic=1.)
    top = mapped(m, "Warm-grey low-glare barn roofing", "barn-roof", metallic=1.)
    m.quad(wall, [(.5, 0., -.5), (-.5, 0., -.5), (-.5, 1., -.5), (.5, 1., -.5)])
    m.quad(top, [(-.5, 0., .5), (.5, 0., .5), (.5, 0., -.5), (-.5, 0., -.5)])
    return m


def repeats(document):
    document["samplers"][0].update(wrapS=10497, wrapT=10497)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="livestock-fixtures-") as tmp:
        folder = Path(tmp)
        textures(folder)
        for fixture in (stock_hopper, feeder, drinker, auger):
            fixture(folder).write(output)
        barn_finishes(folder).write(output, configure_scene=repeats)


if __name__ == "__main__":
    main()
