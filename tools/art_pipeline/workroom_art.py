"""Original small gouache panels, lithographic impressions and phosphor artwork."""

from math import cos, sin
from random import Random

from PIL import Image, ImageDraw


def print_panel(folder, orchard):
    """Compose at print scale, with broad colour masses that survive camera minification."""
    width, height = 432, 288
    rng = Random(642109 + int(orchard))
    art = Image.new("RGB", (width, height))
    d = ImageDraw.Draw(art)
    top, bottom = (
        ((101, 151, 160), (239, 204, 152))
        if orchard
        else ((95, 135, 159), (242, 179, 135))
    )
    for y in range(height):
        mix = min(y / 172, 1)
        d.line(
            (0, y, width, y),
            fill=tuple(int(a + mix * (b - a)) for a, b in zip(top, bottom)),
        )
    if orchard:
        d.ellipse((275, 49, 319, 93), fill=(240, 217, 149))
        for base, amp, phase, col in [
            (123, 18, 10, (105, 145, 135)),
            (145, 17, 100, (74, 126, 122)),
            (168, 23, 65, (50, 94, 98)),
        ]:
            ridge = [
                (x, base + amp * cos((x + phase) / 103) + 5 * sin(x / 34))
                for x in range(0, 438, 4)
            ]
            d.polygon(ridge + [(432, 288), (0, 288)], fill=col)
        d.polygon(
            [
                (0, 159),
                (130, 173),
                (206, 158),
                (309, 175),
                (432, 161),
                (432, 288),
                (0, 288),
            ],
            fill=(192, 159, 93),
        )
        d.polygon(
            [
                (0, 222),
                (116, 179),
                (221, 176),
                (223, 179),
                (146, 193),
                (45, 288),
                (0, 288),
            ],
            fill=(222, 192, 136),
        )
        for x, y, s in [(360, 177, 25), (306, 191, 32), (237, 222, 45), (125, 278, 67)]:
            d.line(
                (x, y, x - 4, y - s, x + 6, y - s * 1.40),
                fill=(59, 58, 49),
                width=max(2, s // 10),
            )
            for sign in (-1, 1):
                d.line(
                    (x - 2, y - s * 0.55, x + sign * s * 0.50, y - s * 1.19),
                    fill=(67, 63, 48),
                    width=max(2, s // 14),
                )
            for _ in range(29):
                xx = x + rng.gauss(0, s * 0.29)
                yy = y - s * 1.15 + rng.gauss(0, s * 0.19)
                r = rng.uniform(s * 0.08, s * 0.24)
                d.ellipse(
                    (xx - r, yy - r * 0.65, xx + r, yy + r * 0.55),
                    fill=rng.choice(
                        [(72, 99, 66), (99, 118, 72), (131, 129, 66), (176, 149, 73)]
                    ),
                )
    else:
        d.polygon(
            [
                (0, 131),
                (72, 99),
                (113, 111),
                (184, 77),
                (248, 102),
                (283, 91),
                (350, 112),
                (432, 94),
                (432, 288),
                (0, 288),
            ],
            fill=(112, 123, 137),
        )
        d.polygon(
            [
                (0, 160),
                (85, 128),
                (139, 149),
                (211, 126),
                (310, 143),
                (365, 116),
                (432, 128),
                (432, 288),
                (0, 288),
            ],
            fill=(82, 107, 117),
        )
        d.polygon(
            [(0, 186), (161, 157), (275, 172), (432, 149), (432, 288), (0, 288)],
            fill=(100, 148, 149),
        )
        # A small red-hulled sloop on a tidal reach, carrying two distinct linen sails.
        d.polygon(
            [(189, 197), (234, 198), (271, 189), (262, 202), (211, 210)],
            fill=(145, 71, 48),
        )
        d.line((236, 196, 232, 84), fill=(63, 66, 64), width=3)
        d.polygon([(228, 91), (224, 174), (188, 181)], fill=(246, 225, 185))
        d.polygon([(237, 104), (268, 177), (239, 183)], fill=(216, 197, 157))
        d.polygon(
            [(0, 255), (60, 225), (116, 215), (165, 218), (236, 288), (0, 288)],
            fill=(69, 89, 85),
        )
        for _ in range(110):
            x, y = rng.randrange(432), rng.randrange(172, 274)
            if 175 < x < 273 and y < 214 or x < 175 and y > 220:
                continue
            d.line(
                (x, y, x + rng.randrange(2, 16), y - 1),
                fill=rng.choice([(154, 176, 158), (83, 135, 140), (193, 183, 143)]),
                width=2,
            )
    pix = art.load()
    for y in range(height):
        for x in range(width):
            n = rng.randint(-6, 6) + int(1.7 * sin(x * 0.8) * cos(y * 1.3))
            pix[x, y] = tuple(max(0, min(255, v + n)) for v in pix[x, y])
    name = "workroom-orchard" if orchard else "workroom-tidal-reach"
    art.save(folder / (name + ".png"), optimize=True)


def stock_screen(folder):
    im = Image.new("RGB", (384, 256), (18, 44, 50))
    d = ImageDraw.Draw(im)
    d.rectangle((9, 8, 374, 246), outline=(85, 158, 150), width=3)
    d.rectangle((15, 16, 368, 51), fill=(137, 198, 172))
    d.text(
        (28, 25), "WORKROOM   /   MATERIAL REGISTER", fill=(24, 55, 62), stroke_width=0
    )
    d.text((28, 67), "CURRENT FLOOR    /    STOCK UNITS", fill=(188, 218, 183))
    for y in range(194, 232, 12):
        d.line((29, y, 348, y), fill=(60, 124, 119))
    d.rectangle((29, 200, 79, 205), fill=(121, 171, 148))
    d.rectangle((96, 213, 161, 218), fill=(122, 174, 144))
    for y in range(1, 255, 5):
        d.line((11, y, 371, y), fill=(35, 70, 74), width=1)
    im.save(folder / "workroom-display.jpg", quality=96)
