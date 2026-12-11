"""Original hand-drawn CRT broadcasts, phosphor reflections and cabinet veneer."""

from math import cos, sin
from random import Random

from PIL import Image, ImageDraw


def surfaces(folder):
    rng = Random(5607)
    wood = Image.new("RGB", (384, 192))
    pixels = wood.load()
    for y in range(wood.height):
        for x in range(wood.width):
            grain = y + 1.7 * sin(x * 0.018) + 2 * sin(x * 0.009 + y * 0.043)
            pore = sin(grain * 0.44) + 0.62 * sin(grain * 1.61 + 0.8 * cos(x * 0.039))
            delta = 8 * pore + 3 * sin(y * 0.096) + rng.uniform(-2.8, 2.8)
            pixels[x, y] = tuple(round(c + delta) for c in (150, 97, 61))
    wood.save(folder / "veneer.jpg", quality=91, subsampling=0)

    for name in ("cold", "weather", "local", "music", "test-card"):
        im = Image.new("RGB", (256, 192), (25, 38, 41))
        p = ImageDraw.Draw(im)
        if name == "weather":
            p.rectangle((0, 0, 255, 191), fill=(33, 75, 133))
            for x in range(0, 256, 21):
                p.line((x, 0, x, 192), fill=(56, 100, 155))
            for y in range(0, 192, 20):
                p.line((0, y, 256, y), fill=(56, 100, 155))
            p.polygon(
                [
                    (0, 75),
                    (43, 62),
                    (75, 77),
                    (105, 51),
                    (134, 56),
                    (152, 95),
                    (140, 124),
                    (93, 143),
                    (53, 129),
                    (0, 159),
                ],
                fill=(46, 143, 117),
                outline=(168, 204, 172),
                width=3,
            )
            p.ellipse((145, 24, 210, 89), fill=(251, 195, 60))
            for a in [
                (171, 11, 175, 20),
                (213, 30, 222, 24),
                (221, 57, 234, 57),
                (209, 86, 218, 95),
                (143, 28, 135, 20),
            ]:
                p.line(a, fill=(250, 206, 98), width=5)
            for box in [(133, 76, 172, 110), (152, 66, 195, 109), (179, 81, 214, 111)]:
                p.ellipse(box, fill=(219, 234, 221))
            p.rounded_rectangle((130, 93, 217, 110), radius=8, fill=(219, 234, 221))
            p.rectangle((0, 155, 256, 178), fill=(29, 43, 85))
            for x, color in [
                (19, (238, 193, 71)),
                (46, (171, 201, 215)),
                (136, (80, 139, 185)),
            ]:
                p.rectangle((x, 163, x + (16 if x == 19 else 65), 168), fill=color)
        elif name == "local":
            p.rectangle((0, 0, 256, 192), fill=(94, 103, 151))
            p.ellipse((154, 22, 215, 84), fill=(253, 183, 113))
            p.polygon(
                [
                    (0, 107),
                    (42, 65),
                    (76, 94),
                    (119, 62),
                    (162, 99),
                    (194, 71),
                    (256, 87),
                    (256, 156),
                    (0, 156),
                ],
                fill=(70, 93, 115),
            )
            p.polygon(
                [
                    (0, 115),
                    (48, 107),
                    (91, 124),
                    (152, 106),
                    (256, 129),
                    (256, 170),
                    (0, 170),
                ],
                fill=(92, 137, 132),
            )
            for x, h in [(26, 99), (51, 84), (75, 101), (96, 68), (116, 92)]:
                p.rectangle((x, h, x + 14, 139), fill=(43, 54, 83))
            p.rectangle((0, 145, 256, 188), fill=(136, 52, 52))
            p.rectangle((14, 154, 33, 172), fill=(243, 203, 135))
            for x2, y2 in [(147, 155), (111, 164), (224, 178)]:
                p.rectangle((44, y2, x2, y2 + 3), fill=(240, 216, 177))
        elif name == "music":
            p.rectangle((0, 0, 256, 192), fill=(57, 38, 96))
            p.polygon([(0, 0), (121, 0), (56, 114), (0, 146)], fill=(119, 51, 120))
            p.polygon([(18, 166), (148, 18), (165, 18), (39, 166)], fill=(204, 80, 147))
            p.ellipse(
                (94, 24, 191, 122), fill=(41, 54, 69), outline=(180, 103, 158), width=4
            )
            p.ellipse((116, 47, 171, 101), outline=(91, 122, 132), width=3)
            p.ellipse((128, 58, 158, 89), fill=(239, 172, 76))
            for i, h in enumerate((15, 26, 34, 21, 30, 52, 41, 33, 43, 19, 29, 17)):
                x = 20 + 18 * i
                p.rectangle((x, 160 - h, x + 11, 160), fill=(81, 216, 191))
                p.rectangle((x, 155 - h, x + 11, 158 - h), fill=(242, 191, 100))
        elif name == "test-card":
            # Colour bars, grey steps and a centre target from a local station's test generator.
            inks = [
                (204, 204, 195),
                (210, 173, 49),
                (51, 183, 170),
                (74, 160, 83),
                (178, 80, 152),
                (179, 72, 68),
                (63, 83, 143),
            ]
            for i, color in enumerate(inks):
                p.rectangle((i * 37, 0, i * 37 + 36, 119), fill=color)
                p.rectangle(
                    (i * 37, 145, i * 37 + 36, 192), fill=tuple([36 + i * 27] * 3)
                )
            p.rectangle((0, 120, 255, 144), fill=(28, 34, 40))
            p.ellipse((91, 51, 165, 125), outline=(230, 229, 210), width=4)
            p.line((103, 88, 153, 88), fill=(232, 230, 214), width=3)
            p.line((128, 60, 128, 115), fill=(232, 230, 214), width=3)
        pixels = im.load()
        for y in range(im.height):
            for x in range(im.width):
                u = (x - 127.5) / 128
                v = (y - 95.5) / 96
                if name == "cold":
                    # Soft reflection of a window across the smoked, curved face.
                    streak = max(0, 1 - abs(u + 0.52 + 0.32 * v) / 0.34) ** 3
                    glow = 8 * (1 - 0.42 * (u * u + v * v)) + 15 * streak
                    pixels[x, y] = (
                        round(13 + glow * 0.68),
                        round(24 + glow * 0.92),
                        round(27 + glow),
                    )
                else:
                    field = (0.96 - 0.13 * (u * u + v * v)) * (
                        0.89 if y % 3 == 0 else 1
                    )
                    pixels[x, y] = tuple(
                        min(255, round(c * field)) for c in pixels[x, y]
                    )
        im.save(folder / f"{name}.jpg", quality=93, subsampling=0)
