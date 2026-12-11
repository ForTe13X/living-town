"""Build the original grain box straight truck in metres, nose local -Z.

The four tyres meet Y=0. The centred chassis is 2.3 m by about 5.8 m.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grain158_elevator import smooth_zinc
from build_woodworks import axle, profile_box
from build_workshop157_bench import enamel, finish, mapped


def weave(x, y):
    return .52 * cos(x * tau / 4) * cos(y * tau / 4) + .15 * sin(x * .97 + y * .63)


def tyres(model, rubber, dark, zinc):
    for z in (-1.81, 1.76):
        for x in (-.982, .982):
            width = .246 if z < 0. else .317
            y = .482
            axle(model, rubber, (x, y, z), 0, width, y - .002, 28)
            for offset in (-.073, .073):
                axle(model, dark, (x + offset, y, z), 0, .019, y, 28)
            axle(model, zinc, (x, y, z), 0, width + .018, .281, 20)
            axle(model, dark, (x, y, z), 0, width + .036, .139, 16)
            side = .5 if x > 0. else -.5
            for pin in range(8):
                angle = tau * pin / 8
                bolt = (x + side * (width + .029), y + .188 * cos(angle), z + .188 * sin(angle))
                axle(model, zinc, bolt, 0, .025, .025, 6)
    for z in (-1.81, 1.76):
        rod(model, dark, (-.86, .484, z), (.86, .484, z), .074, .074, 8)
    for x in (-.96, .96):
        model.box(dark, (x, .316, 2.218), (.30, .442, .039))
        model.box(rubber, (x, .31, -1.250), (.254, .332, .029))


def cab(model, paint, glass, dark, zinc, warm, amber):
    x = 1.065
    low_front, high_front, rear = -2.711, -2.401, -.666
    sill, top = 1.565, 2.419
    model.box(paint, (0., 1.188, -1.707), (2.13, .756, 2.01))
    model.box(paint, (0., .846, -2.604), (2.09, .226, .221))
    # A raked windscreen and curved-look roof create a readable separate cab.
    body = [(sill, low_front), (top - .119, high_front), (top, -2.256),
            (top, -.761), (top - .106, rear), (sill, rear)]
    profile_box(model, paint, (-x, x), body)

    low, high = (1.654, -2.691), (2.178, -2.468)
    for a0, a1 in ((-.918, -.034), (.034, .918)):
        model.quad(dark, [(a1 + .024, low[0] - .022, low[1] - .008),
                          (a0 - .024, low[0] - .022, low[1] - .008),
                          (a0 - .022, high[0] + .026, high[1] - .006),
                          (a1 + .022, high[0] + .026, high[1] - .006)])
        model.quad(glass, [(a1, *low), (a0, *low), (a0, *high), (a1, *high)])
        rod(model, dark, (a0 + .125, 1.675, -2.696),
            (a1 - .046, 1.735, -2.672), .012, .012, 6)

    for side in (-1, 1):
        plane = side * 1.074
        profile = [(plane, 1.674, -2.558), (plane, 1.674, -1.115),
                   (plane, 2.190, -1.115), (plane, 2.190, -2.327)]
        model.quad(glass, profile if side < 0 else profile[::-1])
        model.box(dark, (plane, 1.93, -1.680), (.031, .534, .050))
        model.box(zinc, (plane, 1.443, -1.194), (.045, .032, .173))
        model.box(dark, (side * 1.041, .748, -1.016), (.203, .086, .388))
        model.box(zinc, (side * 1.039, .788, -1.011), (.180, .018, .352))
        rod(model, dark, (plane, 1.778, -2.294),
            (side * 1.129, 1.920, -2.528), .022, .022, 6)
        model.box(dark, (side * 1.126, 1.958, -2.526), (.064, .242, .101))

    model.box(dark, (0., 1.238, -2.720), (1.181, .420, .059))
    for y in (1.081, 1.155, 1.229, 1.303, 1.377):
        model.box(zinc, (0., y, -2.757), (1.105, .017, .014))
    for sign in (-1, 1):
        model.box(warm, (sign * .841, 1.170, -2.750), (.253, .155, .044))
        model.box(amber, (sign * .945, 1.003, -2.757), (.113, .071, .041))
        model.box(amber, (sign * .756, 2.383, -2.239), (.093, .058, .073))
    model.box(zinc, (0., .799, -2.827), (2.205, .174, .126))
    model.box(dark, (0., .681, -2.844), (1.669, .070, .091))


def bed(model, cladding, tarp, dark, zinc, red, amber):
    model.box(dark, (0., .784, 1.073), (1.691, .202, 3.455))
    model.box(cladding, (0., 1.594, 1.121), (2.09, 1.252, 3.453))
    for x in (-1.049, 1.049):
        for y in (1.027, 2.192):
            model.box(zinc, (x, y, 1.120), (.075, .086, 3.472))
        for z in (-.570, -.087, .395, .877, 1.360, 1.843, 2.326, 2.824):
            model.box(zinc, (x, 1.642, z), (.057, 1.119, .050))
        for z in (-.425, .761, 2.461):
            model.box(amber, (x, .995, z), (.068, .062, .118))
        model.box(dark, (x, .824, 1.131), (.131, .083, 3.205))

    roof = [(-1.048, 2.174), (-.943, 2.279), (-.57, 2.374), (0., 2.419),
            (.57, 2.374), (.943, 2.279), (1.048, 2.174)]
    front, back = -.578, 2.839
    for (x0, y0), (x1, y1) in pairwise(roof):
        model.quad(tarp, [(x0, y0, front), (x0, y0, back), (x1, y1, back), (x1, y1, front)])
        model.quad(tarp, [(x1, 2.165, front), (x0, 2.165, front),
                          (x0, y0, front), (x1, y1, front)])
        model.quad(tarp, [(x0, 2.165, back), (x1, 2.165, back),
                          (x1, y1, back), (x0, y0, back)])
    for z in (-.528, .176, .88, 1.584, 2.29, 2.785):
        for (x0, y0), (x1, y1) in pairwise(roof):
            rod(model, dark, (x0, y0 + .012, z), (x1, y1 + .012, z), .012, .012, 4)

    model.box(cladding, (0., 1.698, 2.856), (1.955, .989, .042))
    for y in (1.231, 1.692, 2.131):
        model.box(zinc, (0., y, 2.887), (1.976, .065, .032))
    for x in (-.756, .756):
        model.box(dark, (x, 1.674, 2.890), (.077, .676, .036))
        model.box(red, (x, .894, 2.871), (.160, .089, .046))
    model.box(dark, (0., 1.115, 2.858), (.403, .164, .041))
    model.box(zinc, (0., .644, 2.869), (2.072, .098, .064))
    for x in (-.385, .385):
        model.box(zinc, (x, .726, 2.816), (.070, .284, .073))


def build(folder):
    model = Model("grain158-truck", folder)
    green = mapped(model, "Faded pea-green truck enamel", "truck-green", metallic=1.)
    zinc = mapped(model, "Tarnished steel", "truck-steel", metallic=1.)
    tarp = mapped(model, "Olive woven tarp", "olive-tarp", metallic=0.)
    dark = model.material("Frame paint and metal surrounds", (.105, .121, .112), .74, .26)
    rubber = model.material("Brown-black vehicle rubber", (.052, .057, .050), .85)
    glass = model.material("Dusty cool windshield and side glass", (.20, .28, .31), .29, .22)
    warm = model.material("Cream sealed headlamps", (.78, .74, .61), .38)
    amber = model.material("Orange marker lenses", (.78, .34, .058), .41)
    red = model.material("Red tail lenses", (.55, .062, .045), .46)
    for x in (-.486, .486):
        model.box(dark, (x, .624, 0.), (.091, .212, 5.662))
    for z in (-2.42, -1.30, -.20, .84, 1.67, 2.52):
        model.box(dark, (0., .631, z), (1.04, .112, .079))
    tyres(model, rubber, dark, zinc)
    cab(model, green, glass, dark, zinc, warm, amber)
    bed(model, zinc, tarp, dark, zinc, red, amber)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="grain-truck-finishes-") as temporary:
        folder = Path(temporary)
        finish(folder, "truck-green", (127, 143, 106), enamel, .13, 143, 53, 158030)
        finish(folder, "truck-steel", (146, 151, 137), smooth_zinc, .08, 127, 133, 158033)
        finish(folder, "olive-tarp", (80, 84, 61), weave, .24, 192, 0, 158035)
        build(folder).write(output)


if __name__ == "__main__":
    main()
