"""Build original metre-scale ward, cubicle and exam fittings. Requires Python and Pillow."""

import itertools
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_woodworks import axle, turn
from PIL import Image, ImageDraw, ImageFilter

OUTPUT = ROOT / "assets/kits/models"


def linen_texture(folder):
    rng = Random(7843)
    image = Image.new("RGB", (256, 128))
    pixels = []
    for y in range(image.height):
        for x in range(image.width):
            warp = 3 * cos((x + 0.35 * sin(y / 9)) * pi / 2)
            weft = 4 * cos((y + 0.25 * sin(x / 7)) * pi / 3)
            dye = 2 * sin(x / 17) * cos(y / 22)
            v = round(239 + warp + weft + dye + rng.uniform(-2, 2))
            pixels.append((v, v, v))
    image.putdata(pixels)
    image.save(folder / "weave.jpg", quality=95)


def wall_paint():
    """Low-contrast mottling and stipple cut from a periodic field."""
    rng = Random(9341)
    wall = Image.new("RGB", (256, 256))
    pixels = []
    for y in range(256):
        for x in range(256):
            s, t = 2 * pi * x / 256, 2 * pi * y / 256
            stain = (
                4 * sin(3 * s + 2 * t)
                + 3 * cos(2 * s - 4 * t)
                + 2 * cos(7 * s + t) * sin(3 * t)
            )
            value = round(229 + stain + rng.uniform(-4, 4))
            pixels.append((value, value - 2, value - 6))
    wall.putdata(pixels)
    from compile_assets import write_surface_ktx2_triplet
    write_surface_ktx2_triplet(ROOT / "assets/kits/surfaces", "clinical-plaster", wall, 0.79, target_size=512)


def resilient_floor():
    """A metre of flecked sheet flooring, seamless under sampler repetition."""
    rng = Random(38158)
    tile = Image.new("RGB", (256, 256), (218, 215, 202))
    brush = ImageDraw.Draw(tile)
    for _ in range(7200):
        x, y = rng.randrange(256), rng.randrange(256)
        size, shade = rng.choice([1, 1, 1, 2, 2, 3]), rng.randint(-24, 18)
        tint = (218 + shade, 215 + shade, 202 + shade)
        for px in (x, x - 256) if x + size >= 256 else (x,):
            for py in (y, y - 256) if y + size >= 256 else (y,):
                brush.ellipse((px, py, px + size, py + size // 2), fill=tint)
    from compile_assets import write_surface_ktx2_triplet
    write_surface_ktx2_triplet(
        ROOT / "assets/kits/surfaces",
        "clinical-sheet",
        tile.filter(ImageFilter.GaussianBlur(0.32)),
        0.82,
        target_size=512,
    )


def pad(model, material, x0, x1, y0, zhalf, heights, tilt=0.0, wrinkles=0.0):
    """Quilted crown with turned edges. Height offsets follow the length of the pad."""
    xs = [0.0, 0.035, 0.12, 0.28, 0.46, 0.64, 0.80, 0.94, 1.0]
    zs = [-1.0, -0.93, -0.76, -0.4, 0.0, 0.4, 0.76, 0.93, 1.0]

    def top(u, v):
        pinch = max(0.0, 1.0 - min(u, 1.0 - u) * 18.0)
        limit = 1.0 - 0.085 * pinch
        length = x0 + (x1 - x0) * u
        crown = sin(pi * u) ** 0.55 * max(0.0, 1.0 - abs(v) ** 3)
        fold = wrinkles * (sin(16 * u + 1.8 * v) + 0.5 * cos(31 * u - 2 * v)) * crown
        return (
            length,
            y0 + heights[0] + heights[1] * crown + u * tilt + fold,
            zhalf * v * limit,
        )

    for u, a in itertools.pairwise(xs):
        for v, b in itertools.pairwise(zs):
            model.quad(
                material,
                [top(u, v), top(u, b), top(a, b), top(a, v)],
                (v / 2 + 0.5, u, b / 2 + 0.5, a),
            )
    outline = (
        [top(0.0, v) for v in zs]
        + [top(u, 1.0) for u in xs[1:]]
        + [top(1.0, v) for v in reversed(zs[:-1])]
        + [top(u, -1.0) for u in reversed(xs[1:-1])]
    )
    for i, p in enumerate(outline):
        q = outline[(i + 1) % len(outline)]

        def lower(point):
            x, _, z = point
            return (x, y0 + tilt * (x - x0) / (x1 - x0), z * 0.995)

        model.quad(material, [lower(p), lower(q), q, p])


def bed(inputs, *, open_ward=False):
    m = Model("open-ward-bed" if open_ward else "hospital-ward-bed", inputs)
    enamel = m.material("Warm enamel chassis", (0.58, 0.64, 0.59), 0.43, 0.18)
    steel = m.material("Polished rail and hinge", (0.58, 0.64, 0.66), 0.32, 0.68)
    rubber = m.material("Caster tread", (0.032, 0.04, 0.041), 0.87)
    ivory = m.material("Bed ends and bumpers", (0.73, 0.72, 0.60), 0.63)
    piping = m.material("Mattress ticking", (0.36, 0.47, 0.50), 0.71)
    sheets = m.material("Laundered cotton", (0.88, 0.86, 0.76), 0.94, base="weave.jpg")
    spread = m.material(
        "Blue cellular coverlet",
        (0.13, 0.405, 0.825) if open_ward else (0.255, 0.395, 0.535),
        0.98,
        base="weave.jpg",
    )
    band = m.material(
        "Woven blanket binding", (0.48, 0.58, 0.65), 0.95, base="weave.jpg"
    )
    for x in [-0.63, 0.63]:
        m.box(enamel, (x, 0.255, 0), (0.10, 0.07, 0.66))
        for z in [-0.292, 0.292]:
            axle(m, rubber, (x - 0.027, 0.077, z), 2, 0.058, 0.077)
            axle(m, steel, (x - 0.027, 0.077, z), 2, 0.077, 0.026)
            m.box(steel, (x, 0.146, z), (0.036, 0.125, 0.036))
            axle(m, enamel, (x, 0.205, z), 1, 0.055, 0.044)
    for z in [-0.235, 0.235]:
        m.box(enamel, (0, 0.267, z), (1.31, 0.08, 0.055))
        for x in [-0.44, 0.44]:
            m.box(enamel, (x, 0.374, z), (0.088, 0.22, 0.06))
        m.box(steel, (0, 0.47, z), (1.63, 0.05, 0.046))
    m.box(enamel, (0, 0.49, 0), (1.69, 0.058, 0.712))
    pad(m, piping, -0.82, 0.82, 0.517, 0.362, (0.09, 0.012))
    pad(m, sheets, -0.818, 0.818, 0.575, 0.365, (0.069, 0.020), wrinkles=0.004)
    pad(
        m,
        sheets,
        -0.73,
        -0.35,
        0.655,
        0.298,
        (0.055, 0.065),
        tilt=-0.023,
        wrinkles=0.012,
    )
    pad(m, spread, -0.20, 0.82, 0.59, 0.381, (0.085, 0.024), wrinkles=0.014)
    pad(m, band, -0.22, -0.10, 0.661, 0.376, (0.022, 0.014), wrinkles=0.003)
    for x, height in [(-0.862, 0.98), (0.862, 0.84)]:
        for z in [-0.30, 0.30]:
            axle(m, steel, (x, 0.65, z), 1, 0.37, 0.020)
        m.box(ivory, (x, height - 0.055, 0), (0.057, 0.108, 0.702))
        m.box(enamel, (x, height - 0.12, 0), (0.062, 0.030, 0.668))
        m.box(ivory, (x, 0.594, 0), (0.052, 0.105, 0.697))
    for z in [-0.387, 0.387]:
        # Half rails leave a free transfer space at the foot end.
        for x in [-0.65, -0.30, 0.022]:
            axle(m, steel, (x, 0.735, z), 1, 0.25, 0.017)
        for y in [0.705, 0.85]:
            axle(m, steel, (-0.315, y, z), 0, 0.69, 0.018)
        m.box(ivory, (-0.31, 0.869, z), (0.67, 0.033, 0.053))
    return m


def examination(inputs):
    m = Model("clinical-exam-table", inputs)
    bone = m.material("Powder coated case", (0.70, 0.68, 0.55), 0.60, 0.10)
    trim = m.material("Door seals and plinth", (0.085, 0.13, 0.125), 0.76)
    steel = m.material("Drawer pulls and step edges", (0.54, 0.60, 0.58), 0.37, 0.66)
    vinyl = m.material("Deep teal washable vinyl", (0.116, 0.255, 0.258), 0.44)
    paper = m.material("Exam roll paper", (0.91, 0.90, 0.81), 0.95, base="weave.jpg")
    m.box(trim, (0, 0.08, 0), (1.22, 0.16, 0.51))
    m.box(bone, (0, 0.385, 0), (1.34, 0.49, 0.65))
    for x in [-0.30, 0.30]:
        for y in [0.30, 0.48]:
            m.box(trim, (x, y, -0.331), (0.555, 0.163, 0.012))
            m.box(bone, (x, y, -0.340), (0.536, 0.148, 0.018))
            m.box(steel, (x, y + 0.036, -0.364), (0.14, 0.016, 0.033))
    m.box(trim, (0, 0.65, 0), (1.56, 0.08, 0.683))
    pad(m, vinyl, -0.80, -0.11, 0.885, 0.355, (0.057, 0.021), tilt=-0.195)
    pad(m, vinyl, -0.11, 0.79, 0.688, 0.356, (0.058, 0.019))
    # Raised head section, with the upholstery hinge at the level seat.
    axle(m, steel, (-0.12, 0.685, 0), 2, 0.703, 0.03)
    axle(m, paper, (-0.752, 0.888, 0), 2, 0.51, 0.067)
    m.box(steel, (0.65, 0.201, 0), (0.30, 0.042, 0.48))
    m.box(trim, (0.67, 0.23, 0), (0.27, 0.020, 0.45))
    return m


def stool(inputs):
    m = Model("clinical-rolling-stool", inputs)
    rubber = m.material("Black upholstery and casters", (0.044, 0.052, 0.052), 0.56)
    steel = m.material("Chrome swivel column", (0.52, 0.58, 0.60), 0.33, 0.71)
    seat = m.material(
        "Washable stool seat", (0.043, 0.055, 0.058), 0.52, base="weave.jpg"
    )
    turn(
        m,
        seat,
        (0, 0.56, 0),
        1,
        [
            (-0.055, 0),
            (-0.055, 0.17),
            (-0.041, 0.215),
            (0.018, 0.219),
            (0.039, 0.20),
            (0.045, 0.165),
            (0.046, 0),
        ],
        24,
    )
    axle(m, steel, (0, 0.315, 0), 1, 0.38, 0.034)
    for i in range(5):
        a = i * 2 * pi / 5
        x, z = 0.202 * cos(a), 0.202 * sin(a)
        # Step the star-base spokes down from the centre to their swivel housings.
        dx, dz = -0.016 * sin(a), 0.016 * cos(a)
        low = [
            (sx * x + width * dx, y, sx * z + width * dz)
            for sx, y, width in [
                (0, 0.15, -1),
                (0, 0.15, 1),
                (1, 0.075, 1),
                (1, 0.075, -1),
            ]
        ]
        high = [(u, v + 0.029, w) for u, v, w in low]
        for k in range(4):
            j = (k + 1) % 4
            m.quad(steel, [low[k], low[j], high[j], high[k]])
        m.quad(steel, high)
        axle(m, rubber, (x, 0.043, z), 2, 0.052, 0.043, 12)
    return m


def bedside_table(inputs):
    m = Model("mobile-bedside-table", inputs)
    steel = m.material(
        "Adjustable column and lower frame", (0.39, 0.47, 0.48), 0.40, 0.61
    )
    laminate = m.material(
        "Wipeable table surface", (0.71, 0.69, 0.58), 0.51, base="weave.jpg"
    )
    edge = m.material("Sealed impact edge", (0.31, 0.33, 0.29), 0.61)
    tire = m.material("Rubber rollers", (0.040, 0.052, 0.05), 0.85)
    m.box(steel, (-0.28, 0.105, 0), (0.065, 0.058, 0.39))
    for z in [-0.168, 0.168]:
        m.box(steel, (0, 0.11, z), (0.64, 0.045, 0.045))
        for x in [-0.27, 0.26]:
            axle(m, tire, (x, 0.047, z), 2, 0.052, 0.047, 12)
    m.box(steel, (-0.27, 0.36, 0), (0.065, 0.49, 0.065))
    m.box(steel, (-0.27, 0.68, 0), (0.050, 0.35, 0.049))
    m.box(edge, (-0.205, 0.59, 0), (0.08, 0.027, 0.040))
    m.box(edge, (0, 0.846, 0), (0.72, 0.047, 0.45))
    m.box(laminate, (0, 0.874, 0), (0.707, 0.014, 0.438))
    return m


def cubicle(inputs, shared=False):
    m = Model("shared-ward-divider" if shared else "ward-privacy-track", inputs)
    track_z = 0.0 if shared else 0.422
    cloth_width = 1.48 if shared else 0.62
    steel = m.material("Brushed track", (0.49, 0.56, 0.57), 0.43, 0.57)
    canvas = m.material(
        "Blue privacy twill", (0.17, 0.34, 0.49), 0.99, base="weave.jpg"
    )
    hem = m.material("Reinforced hem", (0.22, 0.39, 0.52), 0.96, base="weave.jpg")
    # Wall-side uprights fit inside the bedside footprint even below a cutaway roof.
    for x in [-0.79, 0.79]:
        axle(m, steel, (x, 1.08, track_z), 1, 2.16, 0.016, 10)
        m.box(steel, (x, 0.022, track_z), (0.077, 0.035, 0.055))
    m.box(steel, (0, 2.15, track_z), (1.67, 0.043, 0.044))
    count = 48

    def point(i, y):
        u = i / count
        x = -0.78 + u * cloth_width
        wave = sin(u * 12 * pi)
        return (
            x,
            y + (0.012 * cos(u * 11 * pi) if y < 0.60 else 0),
            track_z - 0.013 + wave * (0.022 + 0.016 * (2.08 - y) / 1.7),
        )

    for low, high, mat in [
        (0.36, 0.414, hem),
        (0.414, 1.95, canvas),
        (1.95, 2.06, hem),
    ]:
        for i in range(count):
            pts = [point(i, low), point(i + 1, low), point(i + 1, high), point(i, high)]
            m.quad(mat, pts, (i / count, 0, (i + 1) / count, 1))
            m.quad(mat, list(reversed(pts)), (i / count, 0, (i + 1) / count, 1))
    for i in range(0, count + 1, 8):
        x, _, z = point(i, 2.06)
        axle(m, steel, (x, 2.10, z), 1, 0.081, 0.009, 8)
    return m


if __name__ == "__main__":
    resilient_floor()
    wall_paint()
    with TemporaryDirectory() as staging:
        folder = Path(staging)
        linen_texture(folder)
        for build in (bed, examination, stool, bedside_table, cubicle):
            build(folder).write(OUTPUT)
        bed(folder, open_ward=True).write(OUTPUT)
        cubicle(folder, shared=True).write(OUTPUT)
