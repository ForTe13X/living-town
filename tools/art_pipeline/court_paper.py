"""Small clerical print matter and two original relief-print compositions."""

from math import hypot, pi, sin
from random import Random

from PIL import Image, ImageDraw


def records(folder):
    rng = Random(60004)
    im = Image.new("RGB", (336, 208), (19, 47, 45))
    d = ImageDraw.Draw(im)
    d.rectangle((12, 12, 323, 35), fill=(73, 127, 100))
    d.text((21, 19), "RECORD INDEX   /   03", fill=(222, 231, 175))
    for row in range(8):
        y = 49 + row * 17
        d.text((20, y), f"{21 + row:03}", fill=(157, 185, 141))
        for x, n in [(68, 54), (162, 32), (242, 39)]:
            d.rectangle((x, y + 2, x + rng.randint(10, n), y + 5), fill=(145, 184, 148))
        d.line((19, y + 12, 315, y + 12), fill=(51, 85, 72))
    d.rectangle((17, 190, 126, 193), fill=(113, 151, 118))
    for y in range(3, 208, 5):
        d.line((0, y, 336, y), fill=(30, 57, 49))
    im.save(folder / "clerical-display.jpg", quality=94)
    im = Image.new("RGB", (256, 198), (221, 212, 177))
    d = ImageDraw.Draw(im)
    d.rectangle((8, 12, 246, 35), outline=(110, 90, 64), width=2)
    d.text((15, 18), "SERVICE RECORD   /   INDEX", fill=(74, 74, 62))
    for y in range(52, 185, 18):
        d.line((11, y + 9, 240, y + 9), fill=(146, 154, 133))
        for left in [15, 73, 158, 198]:
            d.line(
                [
                    (left + i * 2, y + 4 + rng.randrange(-2, 3))
                    for i in range(rng.randrange(3, 15))
                ],
                fill=(84, 78, 66),
            )
    im.save(folder / "clerical-form.jpg", quality=94)


def woodcut(image, rng):
    pixels = image.load()
    for y in range(image.height):
        for x in range(image.width):
            n = rng.choice([-3, -2, -1, 0, 1, 2, 3])
            pixels[x, y] = tuple(max(0, min(255, v + n)) for v in pixels[x, y])
    d = ImageDraw.Draw(image)
    for _ in range(2200):
        x, y = rng.randrange(image.width), rng.randrange(image.height)
        p = pixels[x, y]
        d.line(
            (x, y, x + rng.randrange(1, 5), y), fill=tuple(min(255, 10 + v) for v in p)
        )


def botanical(out):
    rng = Random(60214)
    im = Image.new("RGB", (462, 312), (215, 203, 166))
    d = ImageDraw.Draw(im)
    d.rectangle((18, 16, 443, 296), fill=(177, 185, 154))
    d.ellipse((232, 32, 383, 181), fill=(216, 195, 148))
    for j in range(55):
        x = rng.randint(25, 428)
        y = rng.randint(27, 280)
        d.line((x, y, x + rng.randrange(4, 17), y - 2), fill=(167, 175, 146))
    inks = [(52, 89, 77), (58, 97, 80), (79, 112, 91), (104, 130, 99)]

    # Pairwise taper, mobile angle and a pale central vein distinguish individual leaflets.
    def frond(stem, end, step, shade):
        x, y = stem
        xx, yy = end
        vx, vy = xx - x, yy - y
        length = hypot(vx, vy)
        ux, uy = vx / length, vy / length
        dx, dy = -uy, ux
        d.line((x, y, xx, yy), fill=inks[shade], width=3)
        for i in range(1, step):
            t = i / step
            for sign in [-1, 1]:
                t2 = t + (0.018 if sign < 0 else 0)
                bx, by = x + vx * t2, y + vy * t2
                reach = (
                    (0.44 + 0.56 * sin(pi * t2))
                    * min(38, length * 0.29)
                    * (1 + rng.uniform(-0.14, 0.14))
                )
                ex, ey = (
                    bx + sign * dx * reach + ux * (reach * 0.50),
                    by + sign * dy * reach + uy * (reach * 0.50),
                )
                lx, ly = ex - bx, ey - by
                pts = [
                    (bx, by),
                    (bx + 0.42 * lx - 0.16 * ly, by + 0.42 * ly + 0.16 * lx),
                    (bx + 0.73 * lx - 0.09 * ly, by + 0.73 * ly + 0.09 * lx),
                    (ex, ey),
                    (bx + 0.42 * lx + 0.13 * ly, by + 0.42 * ly - 0.13 * lx),
                ]
                d.polygon(pts, fill=inks[shade])
                d.line(
                    (bx, by, bx + 0.72 * lx, by + 0.72 * ly),
                    fill=(142, 158, 122),
                    width=1,
                )

    # A splayed branch, built from asymmetrical compound leaves.
    stalk = [(78, 284), (121, 251), (189, 208), (254, 165), (305, 121), (346, 64)]
    d.line(stalk, fill=inks[0], width=6, joint="curve")
    for a, b, n, s in [
        ((120, 251), (67, 143), 8, 2),
        ((146, 237), (189, 281), 7, 1),
        ((186, 210), (161, 78), 9, 0),
        ((216, 189), (327, 196), 8, 2),
        ((254, 165), (255, 51), 8, 1),
        ((283, 140), (399, 133), 8, 0),
        ((304, 122), (287, 39), 6, 2),
        ((322, 100), (405, 62), 6, 1),
        ((332, 82), (352, 32), 5, 0),
    ]:
        frond(a, b, n, s)
    woodcut(im, rng)
    im.save(out / "field-frond-print.png", optimize=True)


def spillway(out):
    rng = Random(602181)
    im = Image.new("RGB", (462, 312), (212, 188, 151))
    d = ImageDraw.Draw(im)
    d.rectangle((15, 14, 446, 297), fill=(191, 159, 125))
    d.ellipse((264, 33, 324, 93), fill=(229, 198, 145))
    d.polygon(
        [
            (15, 133),
            (68, 113),
            (112, 104),
            (154, 116),
            (205, 98),
            (252, 110),
            (323, 86),
            (396, 108),
            (446, 96),
            (446, 242),
            (15, 242),
        ],
        fill=(114, 132, 120),
    )
    d.polygon(
        [
            (15, 155),
            (79, 139),
            (119, 140),
            (167, 120),
            (210, 126),
            (281, 114),
            (351, 124),
            (392, 111),
            (446, 115),
            (446, 259),
            (15, 259),
        ],
        fill=(72, 102, 96),
    )
    d.rectangle((15, 171, 446, 297), fill=(114, 157, 147))
    for i in range(170):
        x, y = rng.randrange(16, 440), rng.randrange(179, 293)
        d.line(
            (x, y, min(445, x + rng.randrange(3, 38)), y - 1),
            fill=rng.choice([(151, 175, 150), (96, 140, 136), (135, 165, 147)]),
        )
    # The curved parapet at the head of a weir narrows into the middle distance.
    d.polygon(
        [
            (15, 165),
            (120, 157),
            (224, 145),
            (296, 128),
            (346, 114),
            (369, 110),
            (367, 117),
            (321, 138),
            (258, 161),
            (163, 183),
            (15, 206),
        ],
        fill=(64, 82, 78),
    )
    for x, y, w, h in [
        (51, 180, 15, 30),
        (118, 171, 13, 25),
        (182, 157, 11, 22),
        (236, 147, 9, 19),
        (281, 135, 8, 15),
        (315, 126, 6, 12),
        (341, 118, 5, 9),
    ]:
        d.polygon(
            [(x, y), (x + w, y - 2), (x + w - 1, y + h), (x + 2, y + h + 4)],
            fill=(83, 91, 78),
        )
        d.line((x + w, y + 2, x + w - 1, y + h), fill=(192, 164, 121), width=2)
    d.line(
        [(15, 161), (120, 153), (224, 141), (296, 125), (346, 111), (370, 107)],
        fill=(211, 184, 137),
        width=4,
    )
    d.polygon(
        [
            (15, 292),
            (15, 256),
            (49, 240),
            (70, 243),
            (111, 226),
            (137, 231),
            (171, 221),
            (194, 230),
            (151, 250),
            (115, 264),
            (88, 288),
            (65, 297),
            (15, 297),
        ],
        fill=(56, 83, 73),
    )
    for x in range(21, 126, 4):
        y = 257 - (x - 21) * 0.22 + rng.randrange(-8, 9)
        d.line(
            (x, y + 6, x + rng.randrange(-12, 2), y - rng.randrange(7, 21)),
            fill=(67, 89, 73),
            width=2,
        )
    woodcut(im, rng)
    im.save(out / "spillway-print.png", optimize=True)


def prints(out):
    botanical(out)
    spillway(out)
