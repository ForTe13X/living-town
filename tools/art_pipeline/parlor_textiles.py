"""Author the v55 parlor's woven floorcloth, chenille and rubbed hide textures."""

from math import cos, sin
from random import Random

from PIL import Image, ImageDraw


def textures(folder):
    rng = Random(57511)
    for fabric in (False, True):
        im = Image.new("RGB", (512, 256))
        color = (150, 174, 176) if fabric else (165, 96, 66)
        cloud = Image.new("L", (32, 16))
        cloud.putdata([rng.randrange(65, 193) for _ in range(512)])
        cloud = cloud.resize(im.size, Image.Resampling.BICUBIC).load()
        px = im.load()
        for y in range(im.height):
            for x in range(im.width):
                delta = (cloud[x, y] - 127) * 0.13 + rng.uniform(-6, 6)
                if fabric:
                    # Warp picks, crosswise slubs and a narrow oatmeal dobby stripe.
                    delta += (5 if x % 4 == 1 else -2) + (
                        4 if (x // 2 + y) % 4 == 1 else -1
                    )
                    delta += 16 if x % 56 in (22, 23, 28, 29) else 0
                else:
                    delta += 3 * cos(x * 0.14 + 1.8 * sin(y * 0.12)) + 2 * sin(
                        x * 0.61 + y * 0.53
                    )
                px[x, y] = tuple(round(c + delta) for c in color)
        im.save(
            folder / ("chenille.jpg" if fabric else "hide.jpg"),
            quality=92,
            subsampling=0,
        )
    wood = Image.new("RGB", (384, 192))
    px = wood.load()
    for y in range(wood.height):
        for x in range(wood.width):
            v = (
                6 * sin(y * 0.2 + 0.88 * sin(x * 0.021))
                + 3 * cos(y * 0.91 + 1.1 * sin(x * 0.019))
                + rng.uniform(-3.1, 3.1)
            )
            px[x, y] = tuple(round(c + v) for c in (137, 86, 56))
    wood.save(folder / "walnut.jpg", quality=91)
    rug = Image.new("RGB", (512, 512), (61, 75, 86))
    pen = ImageDraw.Draw(rug)
    ink, ivory, ochre, madder, sage = (
        (53, 67, 79),
        (205, 184, 146),
        (168, 137, 96),
        (147, 78, 62),
        (125, 142, 130),
    )

    def diamond(x, y, rx, ry, c):
        pen.polygon([(x, y - ry), (x + rx, y), (x, y + ry), (x - rx, y)], fill=c)

    for pad, c, width in [
        (3, ochre, 4),
        (9, ink, 3),
        (14, madder, 6),
        (23, ivory, 2),
        (46, ochre, 4),
        (56, ivory, 2),
    ]:
        pen.rectangle((pad, pad, 511 - pad, 511 - pad), outline=c, width=width)
    for p in range(38, 496, 24):
        for x, y in [(p, 34), (p, 477), (34, p), (477, p)]:
            diamond(x, y, 7, 7, ochre)
            diamond(x, y, 3, 3, madder)
    # Mirrored floral tiles, alternating with an elongated star within the indigo field.
    for j in range(5):
        for i in range(5):
            x, y = 82 + 87 * i, 82 + 87 * j
            diamond(x, y, 28, 20, ochre)
            diamond(x, y, 22, 14, ink)
            diamond(x, y, 14, 10, ivory)
            diamond(x, y, 7, 5, madder)
            for dx, dy in [(-1, 0), (1, 0), (0, -1), (0, 1)]:
                diamond(x + dx * 27, y + dy * 26, 5, 6, sage)
            if i < 4 and j < 4:
                diamond(x + 43, y + 43, 10, 17, madder)
                diamond(x + 43, y + 43, 5, 8, ochre)
    px = rug.load()
    for y in range(512):
        for x in range(512):
            d = (
                rng.uniform(-4.5, 4.5)
                + (3 if y % 4 == 1 else -1)
                + (1.8 if x % 3 == 1 else -0.8)
            )
            px[x, y] = tuple(max(0, min(255, round(c + d))) for c in px[x, y])
    rug.save(folder / "hearth-rug.jpg", quality=94, subsampling=0)
