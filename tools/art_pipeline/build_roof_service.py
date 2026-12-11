"""Build original apartment roof stacks and a low deck drain in metre units.

Local +Y is up. The lowest flashing surface meets the roof at Y=0.
Run: python tools/art_pipeline/build_roof_service.py --output assets/kits/models
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_grain158_elevator import smooth_zinc
from build_grocer164_fixtures import round_corners
from build_parlor_seating import circle_part
from build_workshop157_bench import finish, mapped


def annulus(model, material, x, z, profile, sides=16):
    """Turn an open profile so the pipe's inner return remains visible."""
    def point(section, index):
        y, radius = section
        angle = tau * index / sides
        return x + radius * cos(angle), y, z + radius * sin(angle)

    for lo, hi in pairwise(profile):
        for i in range(sides):
            model.quad(material, (point(lo, i), point(hi, i), point(hi, i + 1), point(lo, i + 1)))


def bath_stacks(folder):
    model = Model("roof-service-bath-stack", folder)
    zinc = mapped(model, "Pale galvanized plumbing riser", "roof-stack-zinc", metallic=1.)
    sole = model.material("Weathered black flashing skirt", (.061, .071, .072), .91)
    collar = model.material("Oxidized sleeve and compression ring", (.33, .36, .36), .61, .52)
    bore = model.material("Dark bore below the open pipe", (.042, .052, .055), .91)
    bolt = model.material("Galvanized washers and hex heads", (.51, .54, .52), .58, .68)
    for x, z, top, radius, apron in [
        (-.124, .015, .585, .075, .149),
        (.161, -.020, .432, .053, .117),
    ]:
        circle_part(model, sole, (x, 0., z),
                    ((0., apron, apron), (.013, apron, apron), (.029, .94 * apron, .94 * apron)), 16)
        circle_part(model, zinc, (x, 0., z),
                    ((.026, .88 * apron, .88 * apron), (.043, .85 * apron, .85 * apron),
                     (.063, radius + .018, radius + .018)), 16)
        annulus(model, sole, x, z, ((.063, radius + .026), (.105, radius + .017), (.131, radius + .009)))
        annulus(model, collar, x, z, ((.121, radius + .010), (.152, radius + .010), (.155, radius)))
        annulus(model, zinc, x, z, ((.147, radius), (top - .025, radius),
                                  (top - .019, radius + .005), (top - .007, radius + .005),
                                  (top, radius + .002), (top, radius - .013), (top - .036, radius - .015)))
        annulus(model, bore, x, z, ((top - .034, radius - .015), (top - .110, radius - .022)))
        r = radius - .022
        circle_part(model, bore, (x, 0., z), ((top - .116, r, r), (top - .109, r, r)), 12)
        for i in range(4):
            angle = i * tau / 4 + tau / 8
            ax, az = x + .715 * apron * cos(angle), z + .715 * apron * sin(angle)
            circle_part(model, bolt, (ax, 0., az), ((.045, .011, .011), (.055, .010, .010)), 6)
    return model


def drain(folder):
    model = Model("roof-service-drain", folder)
    apron = model.material("Bituminous drain flashing", (.061, .068, .073), .92)
    void = model.material("Shadowed collection basin", (.026, .034, .037), .97)
    frame = mapped(model, "Worn zinc perimeter plate", "roof-drain-zinc", metallic=1.)
    bars = model.material("Dark galvanized grid with raised ribs", (.31, .35, .35), .66, .64)
    caps = model.material("Rounded cast screw heads", (.52, .53, .50), .58, .50)
    round_corners(model, apron, (0., .006, 0.), (.430, .012, .430), .039)
    model.box(void, (0., .012, 0.), (.331, .009, .331))
    for side in (-1., 1.):
        round_corners(model, frame, (side * .179, .023, 0.), (.041, .023, .393), .008)
        round_corners(model, frame, (0., .023, side * .179), (.316, .023, .041), .007)
        for other in (-1., 1.):
            circle_part(model, caps, (side * .179, 0., other * .135),
                        ((.034, .010, .010), (.039, .008, .008)), 8)
    for offset in (-.108, -.054, 0., .054, .108):
        model.box(bars, (offset, .025, 0.), (.016, .015, .318))
        # The transverse ties have a distinct elevation at each intersection.
        model.box(bars, (0., .019, offset), (.318, .010, .014))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="roof-service-finishes-") as temporary:
        folder = Path(temporary)
        finish(folder, "roof-stack-zinc", (156, 165, 164), smooth_zinc, .13, 157, 162, 200632)
        finish(folder, "roof-drain-zinc", (126, 140, 135), smooth_zinc, .15, 177, 151, 200643)
        for model in (bath_stacks(folder), drain(folder)):
            model.write(args.output)


if __name__ == "__main__":
    main()
