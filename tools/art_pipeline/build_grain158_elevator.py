"""Build modular grain elevator meshes from original geometry and finishes.

The silo has a 1 m eave and an XZ radius below 1 m including the ladder.
Scale its X/Z axes by the signed radius and Y by the signed eave height.
Other assets use metres, stand on Y=0 and face their working side along -Z.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from build_workshop157_bench import enamel, finish, mapped


def zinc(x, y):
    waves = 0.65 * cos(x * tau / 5.98) + 0.16 * cos(x * tau / 2.99)
    crystals = 0.19 * cos(x * 0.37 + sin(y * 0.45)) * sin(x * 0.17 - y * 0.63)
    return waves + crystals


def smooth_zinc(x, y):
    brushing = 0.45 * cos(x * .54) * sin(y * .16 + x * .06)
    return brushing + .18 * cos(x * .12 - y * .91)


def textures(folder):
    finish(folder, "silo-waves", (151, 161, 158), zinc, 0.30, 133, 146, 158011)
    finish(folder, "galvanized", (170, 178, 173), smooth_zinc, 0.12, 114, 154, 158012)
    finish(folder, "machine-green", (62, 101, 91), enamel, 0.19, 149, 49, 158014)


def band(model, material, profile, sides, *, follow_profile=False):
    """Revolve open-sided eaves and shell strips with radial facing."""
    def point(ring, ix):
        y, radius = ring
        angle = tau * ix / sides
        return radius * cos(angle), y, radius * sin(angle)

    for start, end in pairwise(profile):
        for i in range(sides):
            uv = (0, 0, 1, 1)
            if follow_profile:
                uv = (start[0], 0, end[0], 1)
            model.quad(
                material, [point(start, i), point(end, i), point(end, i + 1), point(start, i + 1)], uv,
            )


def silo(folder):
    model = Model("grain158-silo", folder)
    shell = mapped(model, "Weathered rolled galvanized bands", "silo-waves", metallic=1.)
    lid = mapped(model, "Galvanized roof panel", "galvanized", metallic=1.)
    bolts = model.material("Dull steel reinforcement and fasteners", (.43, .47, .45), .61, .55)
    plinth = model.material("Board-formed concrete footing", (.39, .37, .33), .87)
    door = model.material("Shadow gray service hatch", (.20, .24, .23), .66, .22)
    warning = model.material("Amber galvanized ladder rails", (.73, .48, .15), .55, .08)
    air = model.material("Dark vent slots", (.078, .101, .087), .83)
    circle_part(model, plinth, (0., 0., 0.), [(0., .960, .960), (.025, .960, .960)], 64)

    # Full-height sheet normals carry corrugations. Real horizontal seams and
    # vertical stiffeners interrupt the highlights at ordinary game distance.
    band(model, shell, [(.023, .922), (.994, .922)], 64, follow_profile=True)
    for y in (.038, .159, .295, .431, .567, .703, .839, .972):
        band(model, bolts, [(y - .006, .922), (y - .002, .929),
                            (y + .002, .929), (y + .006, .922)], 40)
    for i in range(16):
        angle = tau * (i + .50) / 16
        x, z = .929 * cos(angle), .929 * sin(angle)
        rod(model, bolts, (x, .025, z), (x, .982, z), .006, .006, 4)

    # Overhang, overlapping cone and upper cap are separate readable profiles.
    band(model, lid, [(.982, .930), (.990, .963), (1., .963),
                      (1.092, .545), (1.174, .119), (1.183, .119)], 64)
    for i in range(28):
        a = tau * i / 28
        outer = (.956 * cos(a), 1.003, .956 * sin(a))
        inner = (.135 * cos(a), 1.174, .135 * sin(a))
        rod(model, bolts, outer, inner, .0039, .0039, 4)
    circle_part(model, bolts, (0., 0., 0.),
                [(1.172, .117, .117), (1.193, .117, .117),
                 (1.202, .102, .102), (1.218, .102, .102)], 24)
    circle_part(model, lid, (0., 0., 0.), [(1.215, .133, .133), (1.229, .133, .133)], 24)

    # Service access faces the road. The ladder remains inside the signed radius.
    model.box(bolts, (-.224, .131, -.901), (.128, .238, .032))
    model.box(door, (-.224, .132, -.919), (.107, .216, .011))
    model.box(warning, (-.199, .137, -.927), (.029, .016, .013))
    for x in (-.055, .055):
        rod(model, warning, (x, .041, -.953), (x, 1.027, -.953), .005, .005, 6)
        rod(model, warning, (x, 1.027, -.953), (x, 1.045, -.788), .005, .005, 6)
        rod(model, warning, (x, 1.045, -.788), (x, 1.182, -.170), .005, .005, 6)
        for y in (.093, .310, .537, .761, .942):
            rod(model, bolts, (x, y, -.918), (x, y, -.956), .004, .004, 4)
    for i in range(24):
        y = .064 + i * .041
        rod(model, bolts, (-.058, y, -.954), (.058, y, -.954), .004, .004, 5)
    for z, y in ((-.805, 1.045), (-.703, 1.069), (-.605, 1.087),
                 (-.501, 1.110), (-.397, 1.132), (-.299, 1.155), (-.197, 1.178)):
        rod(model, bolts, (-.057, y, z), (.057, y, z), .004, .004, 5)

    for x in (-.29, .29):
        model.box(lid, (x, 1.093, .415), (.098, .046, .094))
        model.box(air, (x, 1.117, .402), (.079, .032, .061))
        model.box(lid, (x, 1.137, .406), (.099, .017, .088))
    return model


def bucket_tower(folder):
    model = Model("grain158-bucket-tower", folder)
    steel = mapped(model, "Galvanized tower frame", "galvanized", metallic=1.)
    trim = mapped(model, "Painted headhouse cladding", "machine-green", metallic=1.)
    dark = model.material("Dark machinery and flooring", (.16, .20, .18), .71, .27)
    concrete = model.material("Masonry plinth", (.41, .38, .32), .89)
    yellow = model.material("Amber access rails", (.83, .54, .19), .53, .14)
    pane = model.material("Grain headhouse glazing", (.18, .29, .30), .32, .24)

    model.box(concrete, (0., .058, 0.), (.926, .116, .926))
    corners = [(-.38, -.37), (.38, -.37), (.38, .37), (-.38, .37)]
    for x, z in corners:
        model.box(dark, (x, .135, z), (.107, .038, .107))
        model.box(steel, (x, 4.55, z), (.063, 8.82, .063))

    # Coarse perimeter bays and contrasting diagonals read behind the center leg.
    for (x0, z0), (x1, z1) in zip(corners, corners[1:] + corners[:1]):
        for level in range(6):
            low = .156 + level * 1.447
            high = low + 1.447
            rod(model, steel, (x0, low, z0), (x1, low, z1), .019, .019, 4)
            rod(model, dark, (x0, low, z0), (x1, high, z1), .017, .017, 4)
            rod(model, steel, (x1, low, z1), (x0, high, z0), .014, .014, 4)
    for z in (-.104, .104):
        model.box(trim, (0., 4.537, z), (.198, 8.82, .179))
        for y in (1.44, 2.88, 4.32, 5.76, 7.20, 8.64):
            model.box(dark, (0., y, z), (.206, .037, .19))
    model.box(dark, (0.07, .34, -.241), (.298, .461, .172))
    model.box(steel, (0., 8.94, 0.), (.946, .091, .936))
    model.box(trim, (0., 9.55, 0.), (.807, 1.164, .803))

    # Repeated angle frames give the top a distinct headhouse silhouette.
    for x in (-.382, .382):
        for z in (-.382, .382):
            model.box(steel, (x, 9.55, z), (.041, 1.18, .041))
    for y in (9.045, 10.012):
        for z in (-.402, .402):
            model.box(steel, (0., y, z), (.819, .059, .027))
        for x in (-.406, .406):
            model.box(steel, (x, y, 0.), (.026, .059, .805))
    for x in (-.191, .196):
        model.box(dark, (x, 9.619, -.405), (.244, .376, .028))
        model.box(pane, (x, 9.632, -.421), (.194, .315, .014))
        model.box(steel, (x, 9.630, -.429), (.014, .317, .011))
    model.box(steel, (0., 10.162, 0.), (.933, .073, .907))
    model.box(dark, (0., 10.214, .119), (.242, .059, .254))
    model.box(steel, (0., 10.256, .119), (.278, .027, .299))

    # The ladder faces the signed station. Grounded frame and platform share Y.
    for x in (-.128, .128):
        rod(model, yellow, (x, .285, -.439), (x, 8.91, -.439), .012, .012, 6)
        for y in (.33, 2.48, 4.65, 6.83, 8.66):
            rod(model, steel, (x, y, -.437), (x, y, -.357), .012, .012, 4)
    for i in range(29):
        y = .36 + i * .293
        rod(model, steel, (-.127, y, -.439), (.127, y, -.439), .008, .008, 5)
    return model


def square_machine(folder, name):
    model = Model(name, folder)
    paint = mapped(model, "Worn enamel", "machine-green", metallic=1.)
    galvanized = mapped(model, "Brushed steel", "galvanized", metallic=1.)
    dark = model.material("Matted grate and rubber", (.095, .115, .104), .84, .18)
    yellow = model.material("Traffic yellow enamel", (.91, .63, .21), .55, .08)
    red = model.material("Oxide reset and warning", (.64, .15, .077), .58)
    concrete = model.material("Troweled concrete", (.40, .38, .32), .91)
    return model, paint, galvanized, dark, yellow, red, concrete


def intake(folder):
    m, paint, steel, dark, yellow, red, concrete = square_machine(folder, "grain158-intake")
    m.box(concrete, (0., .026, 0.), (.929, .052, .833))
    m.box(dark, (0., .064, -.035), (.825, .024, .681))
    for x in (-.407, .407):
        m.box(yellow, (x, .091, -.037), (.040, .026, .680))
    for z in (-.364, .288):
        m.box(steel, (0., .092, z), (.801, .027, .021))
    for i in range(11):
        z = -.331 + i * .058
        m.box(steel, (0., .103, z), (.772, .021, .016))
    for x in (-.15, .15):
        m.box(steel, (x, .104, -.038), (.017, .025, .646))

    # Waist-high instrument box remains offset to leave the whole grate visible.
    m.box(steel, (.320, .125, .287), (.183, .099, .181))
    m.box(paint, (.320, .470, .287), (.060, .617, .063))
    m.box(paint, (.320, .814, .280), (.228, .224, .192))
    m.box(dark, (.320, .810, .181), (.186, .145, .021))
    m.box(red, (.353, .810, .164), (.037, .043, .018))
    m.box(yellow, (.280, .810, .163), (.027, .034, .016))
    for x in (-.408, .409):
        m.box(red, (x, .126, -.381), (.053, .047, .056))
    return m


def loadout(folder):
    m, paint, steel, dark, yellow, red, concrete = square_machine(folder, "grain158-loadout")
    m.box(concrete, (0., .024, 0.), (.919, .048, .908))
    for x in (-.362, .362):
        for z in (-.267, .312):
            m.box(dark, (x, .088, z), (.122, .078, .119))
            m.box(paint, (x, .613, z), (.045, 1.064, .049))
        m.box(steel, (x, .944, .024), (.041, .053, .597))
        rod(m, dark, (x, .213, .311), (x, .781, -.266), .011, .011, 6)
    m.box(paint, (0., .221, .331), (.771, .055, .049))
    m.box(steel, (0., .257, -.014), (.702, .043, .575))
    # The front deck supports loose stock at Y=.2785, X +/- .310 and
    # Z [-.275,.005]. The hopper and discharge hardware sit behind it.
    m.box(dark, (0., 1.022, .248), (.722, .065, .476))
    m.box(paint, (0., 1.222, .248), (.704, .345, .478))
    m.box(steel, (0., 1.420, .248), (.727, .064, .479))
    for x in (-.315, .315):
        m.box(yellow, (x, 1.211, .022), (.071, .275, .022))

    # Angled hopper cheeks lead to a visible valve and black discharge throat.
    outer = [(-.329, 1.025, .014), (.329, 1.025, .014),
             (.329, 1.025, .472), (-.329, 1.025, .472)]
    mouth = [(-.099, .741, .072), (.099, .741, .072),
             (.099, .741, .272), (-.099, .741, .272)]
    for i in range(4):
        j = (i + 1) % 4
        m.quad(steel, [mouth[i], outer[i], outer[j], mouth[j]])
    m.box(dark, (0., .708, .172), (.197, .080, .201))
    m.box(yellow, (0., .669, .174), (.235, .037, .234))
    m.box(dark, (0., .642, .172), (.182, .029, .182))
    rod(m, red, (.130, .707, .084), (.310, .707, .032), .013, .013, 8)
    m.box(yellow, (0., .344, -.306), (.666, .084, .039))
    for x in (-.240, 0., .240):
        m.box(dark, (x, .345, -.327), (.070, .045, .007))
    return m


def scale(folder):
    m, _, steel, dark, yellow, _, concrete = square_machine(folder, "grain158-scale")
    # Center one full deck on the signed 3 by 7 metre approach, long axis Z.
    # Every seam and the two thresholds have the same .049 m contact height.
    m.box(concrete, (0., .014, 0.), (2.96, .028, 6.96))
    worn = m.material("Wheel-polished galvanized steel", (.73, .76, .70), .66, .60)
    panels = ((-3.48, -3.34), (-1.17, -1.15), (1.15, 1.17), (3.34, 3.48))
    for start, end in panels:
        m.box(dark, (0., .036, (start + end) / 2), (2.90, .026, end - start))
    for start, end in ((-3.34, -1.17), (-1.15, 1.15), (1.17, 3.34)):
        for left, right, metal in ((-1.45, -1.23, steel), (-1.23, -.73, worn),
                                   (-.73, .73, steel), (.73, 1.23, worn),
                                   (1.23, 1.45, steel)):
            m.box(metal, ((left + right) / 2, .036, (start + end) / 2),
                  (right - left, .026, end - start))

    # Raised outer rails remain beyond both tyre tracks and begin at the ends.
    for x in (-1.465, 1.465):
        for start, end, metal in ((-3.48, -3.16, yellow), (-3.16, 3.16, dark),
                                  (3.16, 3.48, yellow)):
            m.box(metal, (x, .044, (start + end) / 2), (.030, .032, end - start))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="grain-elevator-finishes-") as temporary:
        folder = Path(temporary)
        textures(folder)
        for build in (silo, bucket_tower, intake, loadout, scale):
            build(folder).write(output)


if __name__ == "__main__":
    main()
