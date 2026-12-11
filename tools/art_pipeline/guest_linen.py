"""Woven guest linen with original hotel ticking, motel print, folds and turned-down corners."""

from math import cos, exp, pi, sin
from random import Random

from build_court_props import Model, cross, subtract, unit
from build_parlor_seating import rounded
from PIL import Image, ImageDraw


def textiles(folder):
    rng = Random(570049)
    for name, base in [
        ("percale", (227, 221, 198)),
        ("hotel", (74, 103, 118)),
        ("motel", (142, 75, 54)),
    ]:
        im = Image.new("RGB", (384, 384), base)
        d = ImageDraw.Draw(im)
        if name == "hotel":
            for x in range(-32, 416, 42):
                for off, w, c in [
                    (-2, 6, (95, 126, 134)),
                    (5, 2, (189, 163, 101)),
                    (9, 1, (216, 188, 121)),
                ]:
                    d.rectangle((x + off, 0, x + off + w, 384), fill=c)
            for y in range(0, 385, 38):
                d.line((0, y, 384, y), fill=(103, 131, 138), width=2)
        elif name == "motel":
            for y in range(-30, 416, 48):
                for x in range(-40, 424, 49):
                    x += 20 * ((y // 48) % 2)
                    d.polygon(
                        [(x, y - 9), (x + 13, y), (x, y + 9), (x - 13, y)],
                        fill=(186, 139, 91),
                    )
                    d.polygon(
                        [(x, y - 5), (x + 6, y), (x, y + 5), (x - 6, y)],
                        fill=(90, 112, 103),
                    )
                    d.line(
                        (x + 15, y + 7, x + 23, y + 13, x + 27, y + 13),
                        fill=(200, 155, 106),
                        width=2,
                    )
        pix = im.load()
        for y in range(384):
            for x in range(384):
                n = (
                    rng.uniform(-4, 4)
                    + (2 if (x + y) % 3 == 0 else -1)
                    + 1.5 * sin(y * 0.18)
                )
                pix[x, y] = tuple(round(max(0, min(255, c + n))) for c in pix[x, y])
        im.save(folder / (name + ".jpg"), quality=92, subsampling=0)
    im = Image.new("RGB", (384, 192))
    p = im.load()
    for y in range(192):
        for x in range(384):
            g = y + 2.4 * sin(x * 0.021 + y * 0.026) + 0.7 * sin(x * 0.07)
            n = 7 * sin(g * 0.26) + 4 * cos(g * 0.94) + rng.uniform(-3, 3)
            p[x, y] = tuple(round(c + n) for c in (151, 102, 67))
    im.save(folder / "guest-oak.jpg", quality=91, subsampling=0)


def cloth(m, mat, surface, nu, nv, repeat=1):
    def vertex(u, v):
        a = unit(subtract(surface(u + 0.0002, v), surface(u - 0.0002, v)))
        b = unit(subtract(surface(u, v + 0.0002), surface(u, v - 0.0002)))
        return surface(u, v), unit(cross(a, b)), (*a, -1.0), (u * repeat, v)

    verts = {
        (u, v): vertex(u / nu, v / nv) for u in range(nu + 1) for v in range(nv + 1)
    }
    for u in range(nu):
        for v in range(nv):
            m.faces[mat].append(
                [verts[u, v], verts[u + 1, v], verts[u + 1, v + 1], verts[u, v + 1]]
            )


def turn_down_other_side(model):
    """Reflect the used set to the registered sleeper's side, preserving winding and tangent space."""
    model.name += "-right"
    for material, faces in model.faces.items():
        model.faces[material] = [
            [
                (
                    (-p[0], p[1], p[2]),
                    (-n[0], n[1], n[2]),
                    (-t[0], t[1], t[2], -t[3]),
                    uv,
                )
                for p, n, t, uv in reversed(face)
            ]
            for face in faces
        ]
    return model


def linens(folder, hotel, used, wide=False):
    m = Model(
        "guest-"
        + ("hotel" if hotel else "motel")
        + ("-double" if wide else "")
        + "-"
        + ("used" if used else "made"),
        folder,
    )
    white = m.material("Cotton percale", (0.99, 1, 0.98), 0.94, base="percale.jpg")
    pattern = m.material(
        "Jacquard runner" if hotel else "Printed coverlet",
        (1, 1, 1),
        0.92,
        base=("hotel" if hotel else "motel") + ".jpg",
    )
    hem = m.material(
        "Narrow bound selvedge",
        (0.72, 0.63, 0.44) if hotel else (0.56, 0.35, 0.19),
        0.88,
    )

    # The near and far edge of the sheet wrap the real mattress; the interior remains level.
    def across(u):
        q = 2 * u - 1
        if wide:
            return 0.912 * q, max(0, abs(q) - 0.922) / 0.078
        return 0.477 * q, max(0, abs(q) - 0.85) / 0.15

    def sheet(u, v):
        x, drop = across(u)
        z = 0.85 - v * 1.732
        ripple = (0.007 * sin(x * 30 + v * 8) + 0.004 * cos(v * 19)) * (
            1.1 if used else 0.38
        )
        y = (
            0.555
            - 0.143 * drop**1.5
            - 0.075 * max(0, (v - 0.965) / 0.035) ** 1.2
            + ripple
        )
        if used:
            y += 0.029 * sin(v * 25 + x * 8) * exp(-(((v - 0.46) / 0.31) ** 2))
        return x, y, z

    across_count = 60 if wide else 38
    repeat = 2 if wide else 1
    cloth(m, white, sheet, across_count, 42, repeat)

    def throw(u, v):
        x, drop = across(u)
        if hotel:
            head = -0.393 + (0.13 * sin(2.9 * u) + 0.055 * sin(9 * u) if used else 0)
            toe = -0.817
        else:
            head = 0.365 - (
                0.48 * exp(-(((u - 0.19) / 0.36) ** 2)) + 0.059 * sin(8 * u)
                if used
                else 0
            )
            toe = -0.862
        z = head + (toe - head) * v
        # Woven ends hang clear of the rails and form soft folds at the corners.
        ripple = 0.008 * sin(x * 22 + v * 5) + (
            0.041 * sin(v * 17 + u * 9) * exp(-(((v - 0.17) / 0.29) ** 2))
            if used
            else 0
        )
        return (
            x * 1.018,
            0.577 + (0.008 if hotel else 0) - 0.164 * drop**1.4 + ripple,
            z,
        )

    cloth(m, pattern, throw, across_count, 32, repeat)
    for edge in (0.039, 0.946):

        def binding(u, v, start=edge):
            x, y, z = throw(u, start + v * 0.012)
            return x, y + 0.002, z

        cloth(m, hem, binding, across_count, 2)

    # A turned-back hotel sheet or thermally lined motel cuff has its own raised edge and shadow.
    def folded(u, v):
        x, drop = across(u)
        start = 0.405 + (
            0.16 * sin(5.3 * u) - 0.32 * exp(-(((u - 0.23) / 0.31) ** 2))
            if used
            else 0.012 * sin(u * 3)
        )
        z = start - v * (0.17 if hotel else 0.092)
        return (
            x,
            0.589
            - 0.152 * drop**1.4
            + 0.026 * sin(v * pi)
            + (0.028 * sin(u * 15 + v) * sin(v * pi) if used else 0),
            z,
        )

    cloth(m, white, folded, across_count, 8, repeat)

    def pillow(u, v, side, rumpled):
        a, b = 2 * u - 1, 1 - 2 * v
        dx = 0.357 * a * (1 - 0.086 * b**4)
        dz = 0.186 * b * (1 - 0.10 * a**4)
        turn = 0.16 if rumpled else -0.035
        c, s = cos(turn), sin(turn)
        sink = (
            0.039 * exp(-(((a - 0.2) / 0.36) ** 2) - (b / 0.49) ** 2) if rumpled else 0
        )
        crown = 0.109 * (max(0, 1 - a * a) * max(0, 1 - b * b)) ** 0.65
        return (
            dx * c - dz * s + side + (-0.055 if rumpled else 0),
            0.581 + crown - sink,
            0.654 + dx * s + dz * c + (-0.058 if rumpled else 0),
        )

    # Top encloses a narrow gusset with stitched sides.
    for side in [-0.43, 0.43] if wide else [0]:
        shifted = used and side <= 0
        rounded(
            m,
            white,
            (side + (-0.045 if shifted else 0), 0.571, 0.606 if shifted else 0.654),
            (0.69, 0.058, 0.32),
            0.032,
        )
        cloth(m, white, lambda u, v, x=side, r=shifted: pillow(u, v, x, r), 30, 18)
    return m
