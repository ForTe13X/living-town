"""Build the market staff wash station in metres with its front facing local -Z."""

from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_market161_stalls import plate
from build_market162_equipment import foot_pads, molded, stainless
from build_retail154_sales import front_card
from build_workshop157_bench import enamel, finish, mapped


def bake(folder):
    finish(folder, "sink-steel", (180, 189, 188), stainless, .17, 114, 174, 16311)
    finish(folder, "splash-enamel", (193, 214, 205), enamel, .12, 139, 0, 16312)
    finish(folder, "dispenser-polymer", (53, 108, 123), molded, .17, 155, 0, 16313)


def bowl(model, steel, hardware, recess):
    def rim(y, width, front, rear):
        half = width / 2
        return [(-half, y, rear), (half, y, rear), (half, y, front), (-half, y, front)]

    # Continuous rolled rim, flat drainer and sloped bowl. The basin stays open.
    rings = [
        rim(.838, .856, -.335, .351),
        rim(.858, .834, -.324, .340),
        rim(.858, .644, -.247, .174),
        rim(.841, .610, -.230, .158),
        rim(.733, .514, -.184, .116),
    ]
    for outer, inner in zip(rings, rings[1:]):
        for index in range(4):
            next_index = (index + 1) % 4
            model.quad(steel, (outer[index], outer[next_index], inner[next_index], inner[index]))
    model.quad(steel, rings[-1])
    for x in (-.405, .405):
        model.box(steel, (x, .796, .008), (.037, .084, .661))
    for z in (-.315, .327):
        model.box(steel, (0., .796, z), (.834, .084, .037))
    model.box(steel, (0., .723, -.034), (.534, .020, .322))
    model.box(recess, (0., .735, -.031), (.083, .004, .071))
    for index in range(-2, 3):
        model.box(hardware, (index * .015, .738, -.031), (.005, .004, .065))


def staff_wash(folder):
    model = Model("market163-staff-wash", folder)
    steel = mapped(model, "Brushed food-service stainless", "sink-steel", metallic=1.)
    splash = mapped(model, "Cleanable enamel splash guard", "splash-enamel", metallic=0.)
    blue = mapped(model, "Blue molded dispenser shells", "dispenser-polymer", metallic=0.)
    rubber = foot_pads(model)
    fittings = model.material("Satin stainless fittings", (.58, .64, .65), .34, .62)
    shadow = model.material("Drain, dispenser and lens recesses", (.048, .079, .080), .67, .11)
    tissue = model.material("Uncoated paper hand towel", (.88, .86, .77), .96)
    pedal = model.material("Yellow foot actuator", (.73, .43, .076), .58, .13)
    lens = model.material("Opal task light diffuser", (.76, .83, .71), .42)
    model.materials[lens]["emissiveFactor"] = [.31, .43, .32]
    sign = plate(model, folder, "HAND WASH", (28, 78, 94), (239, 238, 204))

    # Open stainless frame with floor-level pads, knee space and visible drain trap.
    for x in (-.362, .362):
        for z in (-.249, .274):
            model.box(rubber, (x, .013, z), (.086, .026, .083))
            height = .74 if z < 0. else 1.411
            model.box(steel, (x, .026 + height / 2, z), (.054, height, .054))
        model.box(steel, (x, .186, .013), (.045, .040, .522))
        model.box(fittings, (x, .798, -.337), (.016, .016, .006))
    model.box(steel, (0., .186, .274), (.723, .050, .045))
    rod(model, fittings, (0., .729, -.034), (0., .408, -.034), .031, .031, 12)
    rod(model, fittings, (0., .408, -.034), (0., .359, .011), .029, .029, 12)
    rod(model, fittings, (0., .359, .011), (0., .359, .083), .029, .029, 12)
    rod(model, fittings, (0., .359, .083), (0., .436, .127), .029, .029, 12)
    rod(model, fittings, (0., .436, .127), (0., .436, .291), .029, .029, 12)
    model.box(steel, (.240, .101, .012), (.060, .052, .533))
    model.box(pedal, (.240, .104, -.249), (.120, .025, .148))
    for z in (-.292, -.264, -.236):
        model.box(rubber, (.240, .120, z), (.104, .008, .010))

    bowl(model, steel, fittings, shadow)
    model.box(fittings, (0., .868, .227), (.096, .021, .083))
    faucet = [(0., .869, .227), (0., 1.026, .227), (0., 1.060, .204),
              (0., 1.060, .109), (0., 1.039, .084), (0., 1.012, .084)]
    for start, end in zip(faucet, faucet[1:]):
        rod(model, fittings, start, end, .020, .020, 14)
    rod(model, shadow, (0., 1.021, .084), (0., 1.004, .084), .021, .021, 14)

    # The suspended panel carries hardware when the camera cuts the annex wall away.
    model.box(splash, (0., 1.139, .295), (.798, .565, .037))
    for x in (-.395, .395):
        model.box(steel, (x, 1.141, .294), (.029, .572, .055))
        for y in (.903, 1.373):
            model.box(fittings, (x, y, .264), (.014, .014, .007))
    model.box(steel, (0., .879, .267), (.805, .033, .077))
    model.box(steel, (0., 1.418, .294), (.804, .030, .060))

    model.box(blue, (-.262, 1.121, .209), (.160, .204, .129))
    model.box(blue, (-.262, 1.224, .211), (.142, .019, .118))
    model.box(shadow, (-.262, 1.126, .143), (.039, .098, .009))
    model.box(tissue, (-.262, 1.104, .137), (.025, .046, .006))
    model.box(fittings, (-.262, 1.013, .167), (.040, .026, .038))
    model.box(blue, (.230, 1.186, .211), (.259, .227, .137))
    model.box(blue, (.230, 1.307, .211), (.239, .019, .119))
    model.box(shadow, (.230, 1.075, .140), (.203, .023, .033))
    model.box(tissue, (.230, 1.050, .125), (.174, .046, .012))
    model.box(tissue, (.230, 1.026, .120), (.168, .010, .017))

    model.box(steel, (0., 1.358, .268), (.397, .109, .024))
    front_card(model, sign, 0., 1.358, .254, .376, .094)
    model.box(steel, (0., 1.460, .259), (.672, .043, .141))
    model.box(shadow, (0., 1.435, .226), (.622, .026, .091))
    model.box(lens, (0., 1.429, .215), (.559, .027, .075))

    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    destination = parser.parse_args().output
    destination.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="market-staff-wash-") as temporary:
        folder = Path(temporary)
        bake(folder)
        staff_wash(folder).write(destination)


if __name__ == "__main__":
    main()
