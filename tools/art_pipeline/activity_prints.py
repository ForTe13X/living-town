"""Original screen phosphor, sheet music, pinned ephemera and woven household rug."""

from random import Random
from PIL import Image, ImageDraw


def paper(folder):
    sheet = Image.new("RGB", (256, 180), "#eee3c3")
    ink = ImageDraw.Draw(sheet)
    ink.text((91, 8), "EVENING STUDY", fill="#3e342e")
    for col in (11, 137):
        for band in (43, 99):
            for staff in (0, 19):
                y = band + staff
                for rule in range(5):
                    ink.line(
                        (col, y + rule * 2, col + 103, y + rule * 2), fill="#736657"
                    )
                for note in range(13):
                    x = col + 5 + note * 8
                    rise = (2, 4, 3, 7, 5, 7, 4)[(note + band + col + staff) % 7]
                    ink.ellipse((x, y + rise - 1, x + 3, y + rise + 1), fill="#342c29")
                    ink.line((x + 3, y + rise, x + 3, y + rise - 8), fill="#342c29")
            for x in (col, col + 50, col + 103):
                ink.line((x, band, x, band + 27), fill="#665748")
    for x in (124, 125, 127, 131):
        ink.line((x, 0, x, 180), fill="#cbbda1")
    sheet.save(folder / "practice.jpg", quality=94)

    screen = Image.new("RGB", (320, 240), "#12393b")
    d = ImageDraw.Draw(screen)
    d.rectangle((11, 14, 307, 226), fill="#174448", outline="#92bd9e", width=3)
    d.rectangle((12, 14, 306, 34), fill="#75a99c")
    d.text((19, 18), "HOME FILES   /   CORRESPONDENCE", fill="#173e42")
    for k, text in enumerate(("LETTERS", "DRAFTS", "JOURNAL", "INBOX", "ARCHIVE")):
        y = 51 + k * 26
        d.rectangle((23, y, 35, y + 9), fill="#96c2a4")
        d.rectangle((24, y - 3, 29, y), fill="#96c2a4")
        d.text((43, y - 2), text, fill="#aecbb4")
    d.rectangle((142, 49, 287, 186), fill="#abc2a6", outline="#d0dbbf", width=2)
    for k, width in enumerate((90, 111, 100, 77, 105, 66, 97, 82, 73)):
        d.line((151, 63 + k * 12, 151 + width, 63 + k * 12), fill="#4b6a60", width=2)
    d.text((21, 203), "09:36   READY", fill="#cad5ae")
    for y in range(1, 240, 4):
        for x in range(320):
            screen.putpixel(
                (x, y), tuple(round(v * 0.83) for v in screen.getpixel((x, y)))
            )
    screen.save(folder / "word-processor.jpg", quality=93)

    for side in (0, 1):
        rng = Random(6521 + side)
        board = Image.new("RGB", (320, 225))
        pix = board.load()
        for y in range(board.height):
            for x in range(board.width):
                n = rng.randint(-17, 18)
                pix[x, y] = (163 + n, 110 + n, 68 + n)
        d = ImageDraw.Draw(board)
        for j, (x, y, w, h, color) in enumerate(
            (
                (17, 22, 89, 70, "#dcd1a7"),
                (133, 17, 82, 105, "#e1dac0"),
                (215, 103, 78, 95, "#e4dfc7"),
                (45, 119, 105, 79, "#b6c6b1"),
            )
        ):
            dx = (j * 13 - 17) * side
            x += dx
            y += ((j % 2) * 15 - 4) * side
            d.rectangle((x + 3, y + 4, x + w + 3, y + h + 4), fill="#846343")
            d.rectangle((x, y, x + w, y + h), fill=color)
            if (j + side) % 3 == 0:
                d.rectangle((x + 5, y + 7, x + w - 5, y + h - 8), fill="#a6c2bd")
                d.polygon(
                    [
                        (x + 5, y + h - 9),
                        (x + 22, y + 31),
                        (x + 41, y + 46),
                        (x + 63, y + 20),
                        (x + w - 5, y + 47),
                        (x + w - 5, y + h - 9),
                    ],
                    fill="#596c62",
                )
                d.ellipse((x + 15, y + 14, x + 28, y + 27), fill="#e1c592")
            else:
                d.text(
                    (x + 7, y + 8),
                    ("TELEPHONE", "SATURDAY", "NOTICE", "OPEN HOUSE")[(j + side) % 4],
                    fill="#4d5146",
                )
                for k in range(5):
                    d.line(
                        (
                            x + 8,
                            y + 30 + 7 * k,
                            x + rng.randint(37, w - 7),
                            y + 30 + 7 * k,
                        ),
                        fill="#87816f",
                        width=2,
                    )
            d.ellipse(
                (x + w // 2 - 3, y + 1, x + w // 2 + 3, y + 6),
                fill=("#984629", "#436350")[j % 2],
            )
        board.save(folder / f"pinboard-{side}.jpg", quality=95)


def carpet(folder, name, colors):
    """Bound repeating pomegranates and curling paired leaves with one continuous woven edge."""
    W, H = 416, 352
    rug = Image.new("RGB", (W, H), colors[0])
    d = ImageDraw.Draw(rug)
    for b, h, c in ((2, 5, 1), (9, 3, 3), (17, 18, 2), (38, 3, 3), (44, 3, 1)):
        d.rectangle((b, b, W - 1 - b, H - 1 - b), outline=colors[c], width=h)

    def flower(x, y, r):
        d.polygon(
            ((x, y - r), (x + r, y), (x, y + r), (x - r, y)),
            fill=colors[1],
            outline=colors[3],
            width=2,
        )
        for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            a = x + dx * r * 0.52
            b = y + dy * r * 0.52
            d.ellipse((a - 3, b - 3, a + 3, b + 3), fill=colors[3])
        d.ellipse(
            (x - r * 0.26, y - r * 0.26, x + r * 0.26, y + r * 0.26), fill=colors[2]
        )

    for x in range(27, W - 24, 22):
        for y in (24, H - 25):
            flower(x, y, 6)
    for y in range(46, H - 43, 23):
        for x in (24, W - 25):
            flower(x, y, 6)
    for j, y in enumerate((72, 121, 174, 227, 280)):
        for i, x in enumerate(range(72 + (j % 2) * 25, W - 45, 54)):
            flower(x, y, 10 if (i + j) % 3 else 14)
            for s in (-1, 1):
                dx = s * 17
                d.arc(
                    (x + dx - 12, y - 9, x + dx + 12, y + 11),
                    20 if s < 0 else 160,
                    210 if s < 0 else 350,
                    fill=colors[2],
                    width=2,
                )
                d.polygon(
                    ((x + dx, y - 3), (x + dx + s * 6, y - 7), (x + dx + s * 6, y)),
                    fill=colors[2],
                )
    rng = Random(31071)
    p = rug.load()
    for y in range(H):
        for x in range(W):
            n = (3 if y % 3 else -8) + (2 if x % 2 else -2) + rng.uniform(-4, 4)
            p[x, y] = tuple(max(0, min(255, round(c + n))) for c in p[x, y])
    rug.save(folder / (name + ".jpg"), quality=93)


def conversation_carpet(folder, name, colors):
    """Quiet stepped medallion and corner spandrels distinguish the conversation setting."""
    width, height = 384, 448
    rug = Image.new("RGB", (width, height), colors[0])
    d = ImageDraw.Draw(rug)
    cx, cy = width // 2, height // 2

    def medallion(x, y, a, b, tint):
        quadrant = (
            (0, -1),
            (0.18, -0.86),
            (0.18, -0.69),
            (0.39, -0.69),
            (0.39, -0.54),
            (0.58, -0.54),
            (0.58, -0.33),
            (0.78, -0.33),
            (0.78, -0.19),
            (0.89, -0.19),
            (1, 0),
        )
        pts = (
            list(quadrant)
            + [(u, -v) for u, v in reversed(quadrant)]
            + [(-u, -v) for u, v in quadrant]
            + [(-u, v) for u, v in reversed(quadrant)]
        )
        d.polygon([(round(x + u * a), round(y + v * b)) for u, v in pts], fill=tint)

    for inset, line, idx in ((2, 4, 2), (9, 2, 3), (15, 16, 1), (34, 3, 3), (42, 2, 1)):
        d.rectangle(
            (inset, inset, width - inset - 1, height - inset - 1),
            outline=colors[idx],
            width=line,
        )
    for x in range(24, width - 20, 16):
        for y in (22, height - 23):
            d.polygon(((x - 5, y), (x, y - 3), (x + 5, y), (x, y + 3)), fill=colors[3])
    for y in range(39, height - 35, 16):
        for x in (22, width - 23):
            d.polygon(((x - 3, y), (x, y - 5), (x + 3, y), (x, y + 5)), fill=colors[3])
    for x in (46, width - 47):
        for y in (47, height - 48):
            sign_x = 1 if x < cx else -1
            sign_y = 1 if y < cy else -1
            for length, color in (
                (65, colors[1]),
                (56, colors[3]),
                (51, colors[2]),
                (35, colors[0]),
            ):
                d.polygon(
                    ((x, y), (x + sign_x * length, y), (x, y + sign_y * length)),
                    fill=color,
                )
    for a, b, idx in (
        (106, 132, 1),
        (98, 122, 3),
        (94, 115, 2),
        (73, 90, 0),
        (63, 76, 3),
        (57, 68, 1),
        (33, 43, 0),
        (22, 30, 2),
        (13, 19, 3),
    ):
        medallion(cx, cy, a, b, colors[idx])
    for y in (76, height - 77):
        medallion(cx, y, 13, 18, colors[1])
        medallion(cx, y, 5, 8, colors[3])
    pix = rug.load()
    rng = Random(11137)
    for y in range(height):
        for x in range(width):
            delta = (4 if x % 2 else -2) + (0 if y % 3 else -7) + rng.uniform(-4, 4)
            pix[x, y] = tuple(max(0, min(255, round(v + delta))) for v in pix[x, y])
    rug.save(folder / (name + ".jpg"), quality=93)


def textures(folder):
    paper(folder)
    carpet(folder, "madder-kilim", ("#8c4e3f", "#b68558", "#465e58", "#d4ad78"))
    carpet(folder, "sage-kilim", ("#677465", "#b89165", "#4e4b3e", "#cbb78a"))
    conversation_carpet(
        folder, "tobacco-medallion", ("#765243", "#483f3c", "#8f7054", "#c1a578")
    )
    conversation_carpet(
        folder, "moss-medallion", ("#747454", "#54493f", "#8f7954", "#c6a774")
    )
