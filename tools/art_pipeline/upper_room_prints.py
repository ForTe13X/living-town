"""Draw the original paper, photographs and small painted canvases for the upstairs rooms."""

from math import sin
from random import Random
from PIL import Image, ImageDraw


def landscape(folder, name, warm):
    """Two independent compositions for the wider room frames and a pocket photograph."""
    rng = Random(6615 + int(warm))
    width, height = 250, 196
    im = Image.new("RGB", (width, height))
    d = ImageDraw.Draw(im)
    upper = (129, 166, 176) if not warm else (166, 151, 141)
    lower = (242, 214, 171)
    for y in range(height):
        t = y / (height - 1)
        d.line(
            (0, y, width, y),
            fill=tuple(round(a + (b - a) * t) for a, b in zip(upper, lower)),
        )
    d.ellipse((166, 31, 184, 49), fill=(243, 216, 151))
    if warm:
        for y, ink, freq in [(89, (145, 136, 123), 1.4), (107, (121, 129, 110), 1.8)]:
            d.polygon(
                [(0, height), (0, y)]
                + [
                    (x, y - 23 * sin(freq * x / 80) + rng.randrange(-2, 3))
                    for x in range(0, width + 9, 7)
                ]
                + [(width, height)],
                fill=ink,
            )
        d.polygon(
            [(0, 140), (62, 120), (135, 131), (250, 106), (250, 196), (0, 196)],
            fill=(137, 129, 70),
        )
        for x, y, size in [(52, 139, 21), (88, 128, 14), (164, 119, 11)]:
            d.rectangle((x, y - size * 0.9, x + size * 1.5, y), fill=(198, 169, 131))
            d.polygon(
                [
                    (x - 3, y - size * 0.8),
                    (x + size * 0.35, y - size * 1.25),
                    (x + size * 1.65, y - size * 0.9),
                ],
                fill=(112, 75, 57),
            )
            d.rectangle(
                (x + size * 0.28, y - size * 0.52, x + size * 0.59, y),
                fill=(69, 72, 63),
            )
        d.polygon([(164, 130), (168, 129), (107, 196), (63, 196)], fill=(187, 157, 108))
    else:
        d.polygon(
            [
                (0, 91),
                (39, 71),
                (69, 87),
                (129, 66),
                (188, 85),
                (233, 70),
                (250, 76),
                (250, 110),
                (0, 108),
            ],
            fill=(114, 139, 140),
        )
        d.rectangle((0, 102, width, height), fill=(115, 151, 155))
        for _ in range(200):
            x = rng.randrange(width)
            y = rng.randrange(102, height)
            d.line(
                (x, y, x + rng.randrange(2, 22), y),
                fill=rng.choice([(158, 178, 174), (101, 144, 152), (134, 162, 160)]),
            )
        d.polygon(
            [(0, 132), (55, 120), (90, 139), (136, 151), (148, 159), (0, 181)],
            fill=(72, 97, 86),
        )
        for x, y, h in [(33, 130, 49), (55, 131, 37), (25, 139, 52), (102, 140, 24)]:
            d.line((x, y - h, x, y), fill=(66, 66, 52), width=2)
            for v in range(3):
                dy = y - h + v * h * 0.18
                d.polygon(
                    [
                        (x, dy - 3),
                        (x - h * (0.12 + 0.03 * v), dy + h * 0.43),
                        (x + h * (0.12 + 0.03 * v), dy + h * 0.43),
                    ],
                    fill=(60 + v * 6, 84 + v * 5, 73 + v * 3),
                )
    pix = im.load()
    for y in range(height):
        for x in range(width):
            n = (1 if x % 3 else -1) + (1 if y % 3 else -1) + rng.uniform(-3.2, 3.2)
            pix[x, y] = tuple(max(0, min(255, round(c + n))) for c in pix[x, y])
    im.save(folder / name, quality=94, subsampling=0)


def papers(folder):
    for i in range(2):
        landscape(folder, ["estuary.jpg", "autumn-road.jpg"][i], bool(i))
    rng = Random(66991)
    # A small album print: two relatives in Sunday clothes in front of the garden hedge.
    portrait = Image.new("RGB", (135, 174), (181, 168, 138))
    brush = ImageDraw.Draw(portrait)
    for _ in range(430):
        x, y = rng.randrange(-8, 135), rng.randrange(111)
        v = rng.randrange(74, 147)
        brush.ellipse((x, y, x + 12, y + 7), fill=(v + 13, v + 7, v - 8))
    for x, y, w in [(48, 70, 29), (88, 88, 24)]:
        brush.polygon(
            [
                (x - w, y + 96),
                (x - w + 5, y + 25),
                (x - 9, y + 14),
                (x + 8, y + 14),
                (x + w - 2, y + 27),
                (x + w + 4, y + 99),
            ],
            fill=(69, 62, 53),
        )
        brush.ellipse((x - 13, y - 18, x + 13, y + 15), fill=(182, 156, 124))
        brush.arc((x - 13, y - 19, x + 14, y + 8), 167, 380, fill=(66, 55, 43), width=6)
        brush.polygon(
            [(x - 9, y + 16), (x, y + 25), (x + 10, y + 14), (x + 5, y + 49)],
            fill=(218, 206, 177),
        )
        brush.line((x - 6, y - 1, x - 2, y - 1), fill=(86, 71, 57), width=1)
        brush.line((x + 2, y - 1, x + 6, y - 1), fill=(86, 71, 57), width=1)
    portrait.save(folder / "portrait.jpg", quality=94, subsampling=0)
    for title, paper, accent, name in [
        ("THE BOROUGH POST", (217, 210, 184), (44, 53, 50), "weekly.jpg"),
        ("FIELD RECORD", (163, 175, 164), (50, 84, 84), "record.jpg"),
        ("AFTER THE STORM", (145, 109, 94), (57, 58, 73), "tape.jpg"),
    ]:
        im = Image.new("RGB", (168, 224), paper)
        d = ImageDraw.Draw(im)
        d.rectangle((6, 10, 162, 46), outline=accent, width=3)
        d.text((14, 21), title, fill=accent)
        d.line((8, 52, 159, 52), fill=accent, width=2)
        d.rectangle((9, 63, 82, 111), fill=accent)
        d.polygon(
            [(12, 106), (34, 84), (47, 96), (60, 76), (81, 107)],
            fill=tuple(min(255, c + 66) for c in accent),
        )
        for j in range(16):
            y = 63 + j * 9
            for col in range(3):
                x = 11 + 51 * col
                if x < 72 and y < 117:
                    continue
                d.line((x, y, x + rng.randrange(22, 47), y), fill=accent)
                d.line(
                    (x, y + 3, x + rng.randrange(24, 46), y + 3),
                    fill=tuple((c + a) // 2 for c, a in zip(paper, accent)),
                )
        d.line((84, 3, 84, 220), fill=tuple(min(255, c + 12) for c in paper))
        im.save(folder / name, quality=92, subsampling=0)
