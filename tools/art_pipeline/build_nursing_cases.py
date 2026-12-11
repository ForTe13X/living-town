"""Birch clinical casework, the associated work chair and a pinboard with original notices."""

from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part, rounded
from build_woodworks import axle
from PIL import Image, ImageDraw


def paper_and_wood(folder):
    rng = Random(611729)
    birch = Image.new("RGB", (448, 256))
    p = birch.load()
    for y in range(birch.height):
        for x in range(birch.width):
            u, v = x / birch.width, y / birch.height
            lane = 14 * v + 0.19 * sin(u * 6.28) + 0.27 * sin(u * 3.3 + v * 5)
            cathedral = sin(lane * 2 * pi + 1.2 * sin(4 * u + 4 * v)) ** 8
            ripple = (
                3 * sin(2 * pi * lane * 0.39)
                + 2 * cos(lane * 29.4)
                + 2.3 * sin(4 * pi * v)
            )
            n = round(ripple - 7.1 * cathedral + rng.uniform(-3.2, 3.2))
            p[x, y] = (min(255, 211 + n), min(255, 172 + n), min(255, 112 + n))
    birch.save(folder / "sliced-birch.jpg", quality=94)
    im = Image.new("RGB", (336, 216), (135, 105, 72))
    d = ImageDraw.Draw(im)
    for _ in range(18000):
        x, y = rng.randrange(336), rng.randrange(216)
        delta = rng.randint(-19, 19)
        d.point((x, y), fill=(135 + delta, 105 + delta, 72 + delta))
    for x, y, w, h, col, title in [
        (17, 21, 81, 105, (222, 219, 194), "WARD"),
        (118, 35, 83, 128, (202, 217, 204), "HOURS"),
        (222, 17, 92, 90, (229, 219, 198), "NOTICE"),
        (194, 125, 102, 68, (218, 211, 182), "VISITORS"),
        (32, 142, 77, 51, (186, 203, 186), "ROUNDS"),
    ]:
        d.rectangle((x + 2, y + 3, x + w + 2, y + h + 2), fill=(103, 85, 63))
        d.rectangle((x, y, x + w, y + h), fill=col)
        d.rectangle((x + 5, y + 8, x + w - 7, y + 21), fill=(101, 128, 114))
        d.text((x + 8, y + 9), title, fill=(236, 237, 218))
        for line in range(y + 27, y + h - 4, 7):
            d.line(
                (x + 6, line, x + rng.randint(w // 2, w - 6), line),
                fill=(132, 136, 118),
            )
        d.ellipse((x + w // 2 - 2, y + 1, x + w // 2 + 2, y + 5), fill=(143, 67, 53))
    im.save(folder / "notice-postings.jpg", quality=95)


def slab(m, mat, ys, outline):
    # The bend connects a left-running bay and a rear-running bay at exact tile edges.
    # Horizontal polygons are triangulated around an interior point, with full-worktop UVs.
    lo, hi = ys
    for i, (x, z) in enumerate(outline):
        u, v = outline[(i + 1) % len(outline)]
        m.quad(mat, [(x, lo, z), (x, hi, z), (u, hi, v), (u, lo, v)])

    # The worktop plan is a pair of abutting rectangles. Splitting its top avoids concave quads.
    def top(x0, x1, z0, z1):
        m.quad(mat, [(x0, hi, z1), (x1, hi, z1), (x1, hi, z0), (x0, hi, z0)])

    mid = outline[4][0]
    top(outline[0][0], outline[1][0], outline[0][1], outline[4][1])
    top(mid, outline[1][0], outline[4][1], outline[2][1])


def pull(m, mat, x, y, z):
    for side in (-1, 1):
        rod(
            m,
            mat,
            (x + side * 0.069, y, z),
            (x + side * 0.069, y, z - 0.032),
            0.007,
            0.008,
            8,
        )
    rod(m, mat, (x - 0.069, y, z - 0.032), (x + 0.069, y, z - 0.032), 0.008, 0.008, 12)


def case(folder, kind):
    m = Model("nursing-" + kind, folder)
    birch = m.material(
        "Clear sealed sliced birch", (0.97, 0.91, 0.80), 0.48, base="sliced-birch.jpg"
    )
    edge = m.material("Natural birch lip", (0.49, 0.34, 0.19), 0.52)
    face = m.material(
        "Front and return veneer", (0.90, 0.83, 0.70), 0.57, base="sliced-birch.jpg"
    )
    reveal = m.material("Recessed shadow line", (0.125, 0.135, 0.112), 0.72)
    sink = m.material("Muted pewter worktop", (0.66, 0.67, 0.56), 0.42)
    steel = m.material("Brushed nickel pulls", (0.55, 0.60, 0.59), 0.32, 0.76)
    if kind == "corner":
        profile = [
            (-0.5, -0.369),
            (0.369, -0.369),
            (0.369, 0.5),
            (-0.369, 0.5),
            (-0.369, 0.369),
            (-0.5, 0.369),
        ]
        slab(m, sink, (0.881, 0.907), profile)
        m.box(reveal, (-0.034, 0.057, 0.032), (0.858, 0.114, 0.852))
        # Broad visible right-hand return is joined to the face at the service corner.
        m.box(birch, (-0.063, 0.493, 0), (0.866, 0.759, 0.704))
        m.box(birch, (0, 0.493, 0.418), (0.704, 0.759, 0.162))
        m.box(edge, (-0.070, 0.858, -0.356), (0.855, 0.037, 0.021))
        m.box(face, (-0.066, 0.495, -0.357), (0.807, 0.702, 0.018))
        pull(m, steel, -0.065, 0.705, -0.370)
        m.box(face, (0.358, 0.491, 0.050), (0.019, 0.705, 0.789))
        for z in (-0.068, 0.072):
            rod(m, steel, (0.365, 0.69, z), (0.397, 0.69, z), 0.007, 0.008, 8)
        rod(m, steel, (0.397, 0.69, -0.068), (0.397, 0.69, 0.072), 0.008, 0.008, 10)
    elif kind == "end":
        # End-on case: the picking face is perpendicular to the neighboring long face.
        m.box(reveal, (0, 0.056, 0.028), (0.617, 0.112, 0.906))
        m.box(birch, (0, 0.486, 0.004), (0.698, 0.755, 0.987))
        m.box(edge, (0, 0.865, 0), (0.723, 0.027, 0.996))
        m.box(sink, (0, 0.894, 0), (0.738, 0.026, 1.0))
        for y, h in [(0.261, 0.258), (0.532, 0.247), (0.746, 0.155)]:
            m.box(face, (0, y, -0.483), (0.664, h, 0.028))
            pull(m, steel, 0, y + 0.029, -0.497)
    else:
        m.box(reveal, (0, 0.056, 0.024), (0.969, 0.112, 0.616))
        m.box(birch, (0, 0.486, 0), (0.994, 0.755, 0.698))
        m.box(reveal, (0, 0.486, -0.351), (0.958, 0.732, 0.014))
        m.box(edge, (0, 0.865, 0), (0.996, 0.027, 0.724))
        m.box(sink, (0, 0.894, 0), (1.0, 0.026, 0.738))
        if kind == "drawers":
            for y, height in [(0.242, 0.231), (0.492, 0.242), (0.729, 0.193)]:
                m.box(
                    face,
                    (0, y, -0.354),
                    (0.927, height, 0.028),
                    (0.04, 0.12, 0.94, 0.95),
                )
                pull(m, steel, 0, y + 0.027, -0.370)
            m.box(steel, (0.316, 0.734, -0.370), (0.091, 0.027, 0.004))
            m.box(sink, (0.316, 0.734, -0.373), (0.073, 0.015, 0.003))
        else:
            for side in [-1, 1]:
                m.box(face, (side * 0.237, 0.485, -0.354), (0.457, 0.707, 0.028))
                pull(m, steel, side * 0.132, 0.708, -0.370)
    return m


def chair(folder):
    m = Model("nursing-task-chair", folder)
    vinyl = m.material("Ink blue wipe-clean upholstery", (0.126, 0.202, 0.239), 0.46)
    welt = m.material("Welded seat welt", (0.206, 0.291, 0.302), 0.55)
    hard = m.material("Charcoal poly shell", (0.106, 0.134, 0.140), 0.58)
    metal = m.material("Brushed chair frame", (0.49, 0.55, 0.53), 0.33, 0.66)
    rubber = m.material("Rubber caster bands", (0.051, 0.062, 0.066), 0.82)
    for i in range(5):
        a = (i + 0.15) * 2 * pi / 5
        x, z = 0.29 * cos(a), 0.29 * sin(a)
        rod(m, hard, (0, 0.157, 0), (x, 0.091, z), 0.030, 0.019, 10)
        rod(m, metal, (x, 0.097, z), (x, 0.052, z), 0.011, 0.011, 8)
        axle(m, rubber, (x, 0.041, z), 0, 0.060, 0.041, 12)
    circle_part(
        m,
        metal,
        (0, 0, 0),
        [
            (0.125, 0.039, 0.039),
            (0.243, 0.038, 0.038),
            (0.256, 0.026, 0.026),
            (0.405, 0.026, 0.026),
        ],
        20,
    )
    rounded(m, hard, (0, 0.420, 0), (0.465, 0.047, 0.439), 0.02)
    rounded(m, welt, (0, 0.444, -0.018), (0.477, 0.035, 0.444), 0.02)
    rounded(m, vinyl, (0, 0.465, -0.022), (0.47, 0.060, 0.438), 0.023)
    for sign in [-1, 1]:
        rod(
            m,
            metal,
            (sign * 0.105, 0.397, 0.142),
            (sign * 0.105, 0.689, 0.229),
            0.014,
            0.014,
            10,
        )
    rounded(m, hard, (0, 0.743, 0.232), (0.438, 0.341, 0.063), 0.027, -0.11)
    rounded(m, vinyl, (0, 0.748, 0.205), (0.430, 0.328, 0.071), 0.030, -0.11)
    return m


def notices(folder):
    m = Model("nursing-noticeboard", folder)
    wood = m.material(
        "Beech notice frame", (0.75, 0.68, 0.54), 0.51, base="sliced-birch.jpg"
    )
    display = m.material(
        "Pinned typed notices on cork", (1, 1, 1), 0.91, base="notice-postings.jpg"
    )
    m.box(wood, (0, 1.702, 0.439), (0.877, 0.606, 0.032))
    m.quad(
        display,
        [
            (0.409, 1.435, 0.420),
            (-0.409, 1.435, 0.420),
            (-0.409, 1.969, 0.420),
            (0.409, 1.969, 0.420),
        ],
    )
    return m


def main():
    p = ArgumentParser(description=__doc__)
    p.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = p.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        paper_and_wood(folder)
        for m in [case(folder, i) for i in ["doors", "drawers", "corner", "end"]] + [
            chair(folder),
            notices(folder),
        ]:
            m.write(out)


if __name__ == "__main__":
    main()
