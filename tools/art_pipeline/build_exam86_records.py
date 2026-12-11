"""Author exam-room records furniture, a framed chart, and the full wash dry ledge."""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT


def image(folder, rng, name, size, shade):
    result = Image.new("RGB", size)
    pixels = result.load()
    for y in range(size[1]):
        for x in range(size[0]):
            grain = rng.randrange(-4, 5) + 3 * sin(y / 13 + sin(x / 22))
            pixels[x, y] = tuple(round(p + grain) for p in shade)
    return result


def textures(folder):
    rng = Random(86155)
    for name, shade in [("enamel", (86, 124, 123)), ("top", (209, 198, 175)),
                        ("steel", (159, 166, 161))]:
        image(folder, rng, name, (224, 200), shade).save(
            folder / f"{name}.jpg", quality=94, subsampling=0
        )
    chart = image(folder, rng, "chart", (420, 520), (225, 216, 189))
    draw = ImageDraw.Draw(chart)
    ink = (51, 86, 84)
    faded = (151, 129, 93)
    draw.rectangle((12, 12, 406, 507), outline=ink, width=4)
    draw.text((210, 49), "HUMAN ANATOMY", fill=ink, anchor="mm",
              font=ImageFont.load_default(size=34))
    draw.line((35, 82, 385, 82), fill=faded, width=2)
    draw.ellipse((181, 108, 239, 174), outline=ink, width=5)
    figure = [
        (191, 171), (187, 191), (150, 198), (129, 240), (107, 312),
        (125, 321), (165, 250), (173, 287), (169, 334), (148, 433),
        (173, 445), (206, 348), (216, 348), (247, 445), (271, 433),
        (252, 334), (247, 287), (255, 250), (296, 321), (313, 312),
        (291, 240), (270, 198), (233, 191), (229, 171),
    ]
    draw.line(figure, width=5, fill=ink, joint="curve")
    draw.line((210, 192, 210, 328), fill=faded, width=3)
    for y in (212, 233, 254, 275):
        draw.arc((175, y, 245, y + 45), 12, 164, fill=faded, width=3)
    for start, end in [
        ((214, 150), (339, 129)), ((267, 219), (368, 212)),
        ((149, 273), (50, 252)), ((234, 348), (355, 376)),
    ]:
        draw.line((start, end), fill=ink, width=2)
        draw.line((end[0] - 10, end[1] + 9, end[0] + 13, end[1] + 9),
                  fill=faded, width=2)
    draw.line((35, 469, 385, 469), fill=faded, width=2)
    draw.text((210, 486), "EXAMINATION ROOM", fill=ink, anchor="mm",
              font=ImageFont.load_default(size=21))
    chart.save(folder / "chart.jpg", quality=95, subsampling=0)

    paper = image(folder, rng, "paper", (192, 256), (232, 220, 192))
    form = ImageDraw.Draw(paper)
    form.text((96, 31), "EXAM LOG", anchor="mm", fill=ink,
              font=ImageFont.load_default(size=30))
    for y in range(62, 234, 19):
        form.line((13, y, 180, y), fill=faded, width=2)
    form.line((54, 58, 54, 224), fill=faded, width=2)
    paper.save(folder / "paper.jpg", quality=95, subsampling=0)


def records(folder):
    model = Model("exam86-records", folder)
    enamel = model.material("Mottled powder enamel", (1, 1, 1), .69, .10, base="enamel.jpg")
    top = model.material("Ivory worktop", (1, 1, 1), .67, base="top.jpg")
    steel = model.material("Brushed handles", (1, 1, 1), .53, .32, base="steel.jpg")
    recess = model.material("Dark cabinet recess", (.16, .21, .20), .78)
    pad = model.material("Oak form board", (.37, .24, .15), .73)
    paper = model.material("Original examination log", (1, 1, 1), .92, base="paper.jpg")

    model.box(recess, (0, .055, .029), (.733, .110, .522))
    model.box(enamel, (0, .501, .006), (.759, .788, .567))
    model.box(recess, (0, .483, -.283), (.682, .707, .012))
    for row, y in enumerate([.272, .481, .684]):
        height = .181 if row != 0 else .197
        model.box(enamel, (0, y, -.297), (.655, height, .027))
        model.box(steel, (.048, y + .041, -.318), (.198, .018, .020))
        model.box(top, (-.178, y + .041, -.314), (.096, .038, .009))
    model.box(top, (0, .889, -.012), (.788, .046, .623))
    model.box(enamel, (0, .952, .283), (.754, .123, .026))
    model.box(pad, (-.239, .924, .034), (.230, .024, .343))
    model.quad(paper, [(-.343, .937, .184), (-.133, .937, .184),
                       (-.133, .937, -.114), (-.343, .937, -.114)])
    model.box(steel, (-.239, .951, .167), (.116, .030, .046))
    model.box(recess, (.269, .931, .205), (.175, .037, .108))
    model.box(top, (.269, .951, .205), (.144, .014, .089))
    return model


def chart(folder):
    model = Model("exam86-chart", folder)
    frame = model.material("Dark green baked frame", (.12, .22, .21), .66, .24)
    paper = model.material("Original framed anatomy study", (1, 1, 1), .77, base="chart.jpg")
    model.box(frame, (0, 0, -.021), (.581, .707, .041))
    model.quad(paper, [(+.273, -.333, -.043), (-.273, -.333, -.043),
                       (-.273, .333, -.043), (+.273, .333, -.043)])
    return model


def ledge(folder):
    model = Model("exam86-wash-ledge", folder)
    steel = model.material("Brushed drain-side ledge", (1, 1, 1), .55, .40, base="steel.jpg")
    enamel = model.material("Powder coating on brackets", (1, 1, 1), .69, .10, base="enamel.jpg")
    model.box(steel, (0, 1.182, .164), (.666, .036, .204))
    model.box(steel, (0, 1.222, .266), (.666, .072, .016))
    for x in [-.327, .327]:
        model.box(steel, (x, 1.217, .164), (.013, .034, .204))
    for x in [-.255, .255]:
        model.box(enamel, (x, 1.101, .261), (.036, .130, .057))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="exam86-records-") as temporary:
        folder = Path(temporary)
        textures(folder)
        for build in (records, chart, ledge):
            build(folder).write(args.output)


if __name__ == "__main__":
    main()
