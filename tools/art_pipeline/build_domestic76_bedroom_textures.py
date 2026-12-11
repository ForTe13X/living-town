"""Original woven fabrics, a small landscape print and a silvered glass finish."""

from math import sin
from random import Random

from PIL import Image, ImageDraw


def woven(image, seed):
    rng = Random(seed)
    pixels = image.load()
    for y in range(image.height):
        for x in range(image.width):
            thread = 2 if (x + 2 * y) % 4 == 0 else -1
            tint = rng.randrange(-4, 5) + thread + 2 * sin(y / 5)
            pixels[x, y] = tuple(round(min(255, max(0, c + tint))) for c in pixels[x, y])


def cloth_maps(folder):
    cotton = Image.new("RGB", (256, 256), (228, 215, 187))
    woven(cotton, 76011)
    cotton.save(folder / "domestic-bedroom-cotton.jpg", quality=91)

    quilt = Image.new("RGB", (384, 384), (87, 119, 126))
    draw = ImageDraw.Draw(quilt)
    for x in [43, 144, 240, 341]:
        draw.rectangle((x - 9, 0, x + 9, 384), fill=(72, 100, 115))
        draw.line((x, 0, x, 384), fill=(203, 175, 122), width=3)
        draw.line((x + 4, 0, x + 4, 384), fill=(170, 124, 91), width=2)
    for y in [28, 97, 153, 218, 274, 334]:
        draw.line((0, y, 384, y), fill=(104, 136, 143), width=2)
        for x in [91, 192, 291]:
            draw.polygon(
                [(x - 15, y), (x, y - 9), (x + 15, y), (x, y + 9)],
                fill=(119, 147, 146),
            )
            draw.line(
                [(x - 8, y), (x, y - 4), (x + 8, y), (x, y + 4), (x - 8, y)],
                fill=(193, 169, 122),
                width=2,
            )
    draw.rectangle((0, 356, 383, 383), fill=(125, 78, 69))
    draw.line((0, 362, 383, 362), fill=(217, 185, 135), width=3)
    draw.line((0, 375, 383, 375), fill=(179, 132, 97), width=2)
    woven(quilt, 76043)
    quilt.save(folder / "domestic-bedroom-quilt.jpg", quality=93, subsampling=0)


def landscape_map(folder):
    art = Image.new("RGB", (384, 241))
    draw = ImageDraw.Draw(art)
    for y in range(241):
        fade = y / 115
        sky = tuple(round(a + min(1, fade) * (b - a)) for a, b in
                    zip((126, 151, 162), (228, 211, 170), strict=True))
        draw.line((0, y, 383, y), fill=sky)
    draw.polygon([(0, 62), (49, 50), (86, 51), (121, 64), (170, 68), (164, 74),
                  (86, 67), (51, 68), (0, 78)], fill=(208, 196, 169))
    draw.polygon([(179, 34), (220, 28), (259, 31), (288, 46), (342, 52),
                  (331, 57), (261, 49), (215, 45)], fill=(199, 190, 177))
    draw.polygon([(0, 108), (56, 82), (89, 74), (126, 83), (153, 105),
                  (220, 91), (261, 79), (310, 93), (383, 81), (383, 144),
                  (0, 155)], fill=(100, 123, 123))
    draw.polygon([(0, 132), (56, 116), (121, 124), (183, 119), (242, 126),
                  (281, 110), (339, 105), (383, 111), (383, 162), (0, 172)],
                 fill=(115, 137, 100))
    draw.polygon([(0, 151), (76, 145), (132, 143), (210, 163), (264, 155),
                  (321, 146), (383, 152), (383, 240), (0, 240)], fill=(155, 146, 96))
    # A river bends from the low ridge, widening across the near field.
    draw.polygon([(214, 136), (212, 144), (184, 155), (169, 166), (186, 181),
                  (223, 183), (260, 201), (274, 240), (339, 240), (289, 212),
                  (260, 185), (208, 173), (195, 163), (218, 149), (229, 138)],
                 fill=(104, 145, 149))
    draw.line([(216, 142), (194, 155), (182, 163), (205, 178), (242, 183),
               (277, 207), (305, 237)], fill=(180, 181, 146), width=3)
    draw.polygon([(0, 206), (49, 202), (84, 192), (136, 202), (155, 220),
                  (166, 240), (0, 240)], fill=(88, 107, 70))
    draw.polygon([(299, 223), (342, 209), (383, 210), (383, 240), (335, 240)],
                 fill=(143, 111, 75))
    draw.polygon([(84, 145), (111, 126), (133, 139), (130, 154), (84, 157)],
                 fill=(155, 91, 67))
    draw.polygon([(80, 145), (111, 122), (135, 136), (130, 141), (111, 130),
                  (87, 149)], fill=(86, 84, 71))
    draw.rectangle((106, 143, 115, 155), fill=(111, 74, 58))

    rng = Random(76065)
    for x, height in [(18, 54), (35, 42), (69, 36), (338, 33), (361, 47), (374, 55)]:
        foot = 196 + (x % 19)
        draw.line((x, foot - height // 2, x - 2, foot), fill=(87, 77, 61), width=4)
        for _ in range(24):
            dx = rng.randrange(-16, 17)
            y = foot - height + rng.randrange(-8, 20) + abs(dx) // 2
            draw.ellipse((x + dx - 7, y - 4, x + dx + 7, y + 4),
                         fill=rng.choice([(77, 103, 82), (93, 117, 88), (112, 130, 91)]))
    for _ in range(210):
        x = rng.randrange(384)
        y = rng.randrange(178, 241)
        if x < 150 or x > 335:
            draw.line((x, y, x + rng.randrange(2, 8), y - 1),
                      fill=rng.choice([(167, 145, 90), (121, 117, 74), (132, 116, 75)]))
    woven(art, 76093)
    art.save(folder / "domestic-bedroom-landscape.jpg", quality=94, subsampling=0)


def mirror_map(folder):
    glass = Image.new("RGB", (176, 384))
    pixels = glass.load()
    for y in range(glass.height):
        for x in range(glass.width):
            sweep = 1 - abs(x / glass.width + 0.70 * y / glass.height - 0.77)
            band = max(0, 1 - abs(x / glass.width + 0.72 * y / glass.height - 0.70) * 6)
            light = round(29 * sweep + 28 * band)
            pixels[x, y] = (121 + light, 143 + light, 146 + light)
    glass.save(folder / "domestic-bedroom-silver.jpg", quality=92)
