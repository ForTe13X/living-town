"""Build the original wash-down privacy screen and exam consultation equipment."""

from argparse import ArgumentParser
from math import cos, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT


def textures(folder):
    rng = Random(120622)
    cloth = Image.new("RGB", (320, 496))
    for y in range(cloth.height):
        for x in range(cloth.width):
            grain = rng.randrange(-2, 3) + 1.6 * sin(x / 26 + sin(y / 29))
            ridge = 3.2 * cos(tau * x / 5) * cos(tau * y / 4)
            base = (104, 148, 149)
            if y > 425:
                base = (78, 117, 119)
            if x < 11 or x > 308 or y in (18, 420, 424, 476):
                base = (151, 182, 174)
            cloth.putpixel((x, y), tuple(round(c + grain + ridge) for c in base))
    label = ImageDraw.Draw(cloth)
    label.rounded_rectangle((23, 26, 105, 53), radius=3, fill=(211, 223, 199))
    label.text((64, 39), "WIPE CLEAN", anchor="mm", fill=(45, 72, 73),
               font=ImageFont.load_default(size=11))
    cloth.save(folder / "panel.jpg", quality=92, subsampling=0)

    screen = Image.new("RGB", (300, 200), (22, 46, 45))
    draw = ImageDraw.Draw(screen)
    draw.rounded_rectangle((5, 5, 294, 194), radius=12, fill=(21, 43, 43),
                           outline=(122, 166, 149), width=2)
    draw.text((22, 24), "BP / PULSE", fill=(176, 224, 185),
              font=ImageFont.load_default(size=28))
    draw.line((21, 66, 278, 66), fill=(93, 167, 142), width=3)
    draw.text((148, 114), "READY", anchor="mm", fill=(200, 225, 164),
              font=ImageFont.load_default(size=40))
    draw.line((23, 157, 277, 157), fill=(66, 111, 106), width=3)
    for x in (39, 64, 89):
        draw.ellipse((x, 172, x + 8, 180), fill=(124, 180, 145))
    screen.save(folder / "display.png")


def front_back(model, material, width, low, high, thickness):
    x, z = width / 2, thickness / 2
    model.quad(material, [(x, low, -z), (-x, low, -z),
                          (-x, high, -z), (x, high, -z)])
    model.quad(material, [(-x, low, z), (x, low, z),
                          (x, high, z), (-x, high, z)])


def wheel(model, rubber, hub, x, z):
    y, radius, half = .038, .038, .012
    rim = [(radius * cos(tau * i / 12), radius * sin(tau * i / 12))
           for i in range(12)]
    for i, (dy, dz) in enumerate(rim):
        ey, ez = rim[(i + 1) % len(rim)]
        model.quad(rubber, [(x - half, y + dy, z + dz), (x - half, y + ey, z + ez),
                            (x + half, y + ey, z + ez), (x + half, y + dy, z + dz)])
        for sign in (-1, 1):
            side = x + sign * half
            inner = .44
            face = [(side, y + dy, z + dz), (side, y + dy * inner, z + dz * inner),
                    (side, y + ey * inner, z + ez * inner), (side, y + ey, z + ez)]
            model.quad(rubber, face if sign < 0 else list(reversed(face)))
    model.box(hub, (x, y, z), (.028, .033, .033))


def privacy_screen(folder):
    model = Model("exam120-privacy-panel", folder)
    frame = model.material("Ivory powder-coated aluminum", (.72, .76, .69), .48, .22)
    ends = model.material("Sea-green frame caps", (.18, .32, .31), .48, .07)
    rubber = model.material("Dark medical caster rubber", (.047, .060, .060), .83)
    hub = model.material("Brushed caster hardware", (.40, .44, .42), .53, .40)
    latch = model.material("Ochre locking pedals", (.75, .42, .145), .56)
    panel = model.material("Wipeable coated privacy textile", (1, 1, 1), .64,
                           base="panel.jpg")
    backing = model.material("Sealed textile edge", (.245, .375, .356), .71)

    model.box(backing, (0, .953, 0), (.909, 1.307, .028))
    front_back(model, panel, .909, .2995, 1.6065, .031)
    for y in (.295, 1.617):
        model.box(frame, (0, y, 0), (.925, .035, .046))
        model.box(ends, (0, y - .016, 0), (.917, .004, .048))
    for x in (-.457, .457):
        model.box(frame, (x, .978, 0), (.041, 1.369, .060))
        model.box(ends, (x, 1.65, 0), (.052, .068, .066))
        model.box(ends, (x, .267, 0), (.048, .064, .063))
        for side in (-1, 1):
            model.box(hub, (x, .746, side * .035), (.032, .095, .013))
            model.box(ends, (x, .762, side * .044), (.024, .029, .013))
    for x in (-.351, .351):
        model.box(frame, (x, .167, 0), (.044, .241, .054))
        model.box(frame, (x, .091, 0), (.068, .051, .260))
        for side in (-1, 1):
            z = side * .126
            model.box(ends, (x, .067, z), (.073, .042, .084))
            wheel(model, rubber, hub, x, z)
            model.box(latch, (x, .095, z + side * .017), (.041, .016, .049))
            for ridge in (-.012, 0, .012):
                model.box(ends, (x, .104, z + side * .017 + ridge), (.034, .0025, .0025))
    return model


def consultation_kit(folder):
    model = Model("exam120-consult-kit", folder)
    enamel = model.material("Warm polymer instrument shell", (.73, .76, .69), .42)
    bezel = model.material("Dark soap-resistant surround", (.087, .138, .135), .56)
    cuffs = model.material("Woven pressure cuff", (.11, .20, .24), .88)
    band = model.material("Cuff closure and piping", (.29, .38, .385), .83)
    controls = model.material("Sea-glass tactile keys", (.26, .55, .46), .44)
    display = model.material("Original diagnostic readout", (1, 1, 1), .43,
                             base="display.png")

    model.box(bezel, (0, .006, 0), (.230, .012, .116))
    model.box(enamel, (0, .023, 0), (.229, .026, .116))
    model.box(enamel, (-.028, .117, .016), (.153, .179, .075))
    model.box(bezel, (-.028, .121, -.025), (.149, .169, .013))
    model.quad(display, [( .040, .048, -.033), (-.096, .048, -.033),
                         (-.096, .192, -.033), ( .040, .192, -.033)])
    for x in (-.080, -.050, -.020, .010, .038):
        model.box(controls, (x, .042, -.048), (.015, .012, .015))
    model.box(bezel, (.081, .043, .013), (.062, .014, .075))
    for i in range(16):
        a, b = tau * i / 16, tau * (i + 1) / 16
        def cuff(angle, radius, depth):
            return (.081 + radius * cos(angle), .077 + radius * sin(angle), depth)
        model.quad(cuffs, [cuff(a, .027, .047), cuff(a, .027, -.023),
                           cuff(b, .027, -.023), cuff(b, .027, .047)])
        model.quad(cuffs, [cuff(b, .019, .047), cuff(b, .019, -.023),
                           cuff(a, .019, -.023), cuff(a, .019, .047)])
        model.quad(band, [cuff(b, .027, -.023), cuff(a, .027, -.023),
                          cuff(a, .019, -.023), cuff(b, .019, -.023)])
        model.quad(band, [cuff(a, .027, .047), cuff(b, .027, .047),
                          cuff(b, .019, .047), cuff(a, .019, .047)])
    model.box(band, (.082, .107, .009), (.033, .012, .037))
    model.box(bezel, (.054, .063, .037), (.032, .012, .016))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="exam-room-fittings-") as temp:
        folder = Path(temp)
        textures(folder)
        for build in (privacy_screen, consultation_kit):
            build(folder).write(output)


if __name__ == "__main__":
    main()