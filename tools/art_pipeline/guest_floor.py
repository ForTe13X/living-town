"""Original one-metre repeat of low-pile moquette, loop carpet or glazed field tile."""

from random import Random

from build_court_props import Model
from PIL import Image, ImageDraw

GUEST_FLOOR_QUAD = ((-0.5, 0, 0.5), (0.5, 0, 0.5), (0.5, 0, -0.5), (-0.5, 0, -0.5))


def finish(folder, kind):
    tile = kind == "tile"
    motif = kind == "claret"
    base = (192, 203, 191) if tile else (116, 68, 63) if motif else (85, 111, 96)
    image = Image.new("RGB", (256, 256), base)
    draw = ImageDraw.Draw(image)
    if tile:
        for y in range(0, 256, 64):
            for x in range(0, 256, 64):
                tint = 3 if (x + y) % 128 == 0 else -3
                draw.rectangle(
                    (x, y, x + 63, y + 63), fill=tuple(c + tint for c in base)
                )
                draw.rectangle(
                    (x + 1, y + 1, x + 63, y + 63), outline=(153, 165, 155), width=2
                )
                draw.line(
                    (x + 3, y + 62, x + 62, y + 62, x + 62, y + 3), fill=(207, 215, 198)
                )
        for x in (0, 128, 256):
            for y in (0, 128, 256):
                draw.polygon(
                    ((x - 7, y), (x, y - 7), (x + 7, y), (x, y + 7)),
                    fill=(102, 129, 123),
                )
    elif motif:
        for y in range(-32, 289, 64):
            for x in range(-64, 320, 64):
                cx = x + 32 * ((y // 64) % 2)
                for size, tint in [
                    (15, (145, 101, 74)),
                    (11, (111, 71, 66)),
                    (6, (169, 133, 92)),
                ]:
                    draw.polygon(
                        (
                            (cx - size, y),
                            (cx, y - size),
                            (cx + size, y),
                            (cx, y + size),
                        ),
                        fill=tint,
                    )
                for sign in (-1, 1):
                    draw.line(
                        (
                            cx + sign * 17,
                            y + 2,
                            cx + sign * 25,
                            y + 9,
                            cx + sign * 31,
                            y + 9,
                        ),
                        fill=(148, 99, 76),
                        width=2,
                    )
    else:
        for y in range(-16, 272, 16):
            for x in range(-16, 272, 16):
                draw.line(
                    (x, y + 3, x + 8, y + 7, x + 15, y + 3),
                    fill=(97, 121, 103),
                    width=2,
                )
    rng = Random(57507)
    pixels = image.load()
    for y in range(256):
        for x in range(256):
            weave = (1 if (x + y) % 4 == 0 else -1) * (0.8 if tile else 4)
            noise = rng.uniform(-1.5, 1.5) if tile else rng.uniform(-8, 8)
            pixels[x, y] = tuple(
                max(0, min(255, round(c + weave + noise))) for c in pixels[x, y]
            )
    filename = f"{kind}.jpg"
    image.save(folder / filename, quality=94, subsampling=0)
    model = Model("guest-floor-" + kind, folder)
    surface = model.material(kind, (1, 1, 1), 0.45 if tile else 0.97, base=filename)
    model.quad(surface, GUEST_FLOOR_QUAD)
    return model
