"""Paint original foliage and pot finishes; each blade receives one entire continuous UV map."""

from math import cos, exp, pi, sin
from random import Random
from PIL import Image, ImageDraw


def leaf_image(folder, species, seed, palette):
    rng = Random(seed)
    w, h = 96, 256
    im = Image.new("RGB", (w, h))
    pix = im.load()
    low, high = palette
    phase = rng.uniform(0, 8)
    for y in range(h):
        height = 1 - y / (h - 1)
        for x in range(w):
            u = 2 * x / (w - 1) - 1
            ridge = exp(-abs(u) * 16)
            ripples = sin(31 * u + 3 * height + phase)
            if species == "snake":
                band = cos(
                    height * 48 + 2.1 * u + 0.65 * sin(7 * u) + 0.52 * sin(height * 21)
                )
                mix = (
                    0.34
                    + 0.21 * band
                    + 0.12 * cos(height * 92 - 1.7 * u)
                    + 0.13 * height
                )

            elif species == "evergreen":
                fleck = (
                    sin(14 * u + 28 * height)
                    + 0.75 * cos(67 * height - 4 * u)
                    + 0.57 * sin(25 * u - 38 * height)
                )
                mix = 0.18 + 0.54 * (1 - abs(u)) + 0.18 * fleck
            elif species == "dragon":
                mix = 0.24 + 0.22 * height + 0.12 * ripples + 0.25 * (1 - abs(u))
            else:
                mix = (
                    0.21
                    + 0.19 * height
                    + 0.22 * (1 - abs(u))
                    + 0.09 * ripples
                    + 0.07 * cos(35 * height - 5 * abs(u))
                )
            mix = max(0, min(1, mix + ridge * 0.29 + rng.uniform(-0.045, 0.045)))
            rgb = tuple(int(a + (b - a) * mix) for a, b in zip(low, high))
            if species == "snake":
                # Variegated leaf margins remain continuous when their texture is minified.
                edge = abs(u) - 0.68 - 0.055 * sin(height * 16 + phase)
                margin = max(0.0, min(1.0, edge * 9)) * (0.71 + 0.24 * height)
                rgb = tuple(int(c + (rim - c) * margin) for c, rim in zip(rgb, (226, 228, 160)))
            if species == "dragon" and abs(u) > 0.83:
                rgb = (
                    126 + int(18 * height),
                    57 + int(13 * height),
                    53 + int(11 * height),
                )
            pix[x, y] = rgb
    if species in ("evergreen", "cast-iron", "ficus"):
        d = ImageDraw.Draw(im)
        for k in range(4, 20):
            y = k * 12 + rng.randrange(-3, 3)
            for sign in (-1, 1):
                dx = sign * rng.randint(29, 42)
                d.line(
                    [
                        (48, y),
                        (48 + dx * 0.23, y - 4),
                        (48 + dx * 0.7, y - 13),
                        (48 + dx, y - 23),
                    ],
                    fill=tuple(int(0.34 * a + 0.66 * b) for a, b in zip(low, high)),
                    width=1,
                )
    im.save(folder / (species + "-leaf.jpg"), quality=95, subsampling=0)


def pot_image(folder):
    rng = Random(65191)
    im = Image.new("RGB", (128, 192))
    pix = im.load()
    for y in range(192):
        for x in range(128):
            d = round(
                3.2 * sin(y * 0.59)
                + 1.5 * sin(x * 0.45 + y * 0.052)
                + rng.uniform(-3.6, 3.6)
            )
            if rng.random() < 0.022:
                d -= rng.randrange(8, 22)
            pix[x, y] = (230 + d, 225 + d, 214 + d)
    im.save(folder / "kiln-slip.jpg", quality=93)
