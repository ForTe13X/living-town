"""Original washed steel clinical carts, adjustable medical shelving and mobile IV poles."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part, rounded
from build_woodworks import axle


def materials(m):
    chrome = m.material("Satin chromium tubing", (0.59, 0.65, 0.65), 0.27, 0.77)
    steel = m.material("Brushed stainless sheet", (0.57, 0.61, 0.60), 0.39, 0.65)
    enamel = m.material("Blue grey baked enamel", (0.233, 0.304, 0.326), 0.42, 0.39)
    dark = m.material("Dark anodized joint", (0.102, 0.138, 0.15), 0.58, 0.35)
    rubber = m.material("Caster tyre", (0.054, 0.074, 0.072), 0.83)
    return chrome, steel, enamel, dark, rubber


def wheel(m, steel, dark, rubber, x, z, r, axis):
    axle(m, rubber, (x, r, z), axis, r * 0.84, r, 16)
    axle(m, steel, (x, r, z), axis, r * 0.90, r * 0.50, 16)
    m.box(dark, (x, r * 1.59, z + r * 0.2), (r * 0.73, r * 1.21, r * 0.79))
    axle(m, steel, (x, r * 2.18, z + r * 0.2), 1, r * 0.32, r * 0.53, 12)


def cart(folder):
    m = Model("nursing-tool-cart", folder)
    chrome, steel, enamel, dark, rubber = materials(m)
    for x in [-0.264, 0.264]:
        for z in [-0.17, 0.17]:
            wheel(m, chrome, dark, rubber, x, z, 0.062, 0)
            rod(m, chrome, (x, 0.126, z), (x, 0.806, z), 0.016, 0.016, 12)
            circle_part(
                m, dark, (x, 0, z), [(0.738, 0.022, 0.022), (0.762, 0.022, 0.022)], 12
            )
    # Folded trays have a flat picking area clear of all four upturned edges.
    for y, metal in [(0.260, steel), (0.803, chrome)]:
        m.box(metal, (0, y - 0.016, 0), (0.594, 0.032, 0.409))
        for sign in [-1, 1]:
            m.box(metal, (sign * 0.290, y + 0.017, 0), (0.013, 0.034, 0.410))
            m.box(metal, (0, y + 0.012, sign * 0.201), (0.574, 0.024, 0.011))
        m.box(enamel, (0, y - 0.029, -0.207), (0.547, 0.014, 0.008))
    # Swaged raised handle at one narrow end.
    for z in [-0.157, 0.157]:
        rod(m, chrome, (-0.265, 0.793, z), (-0.323, 0.886, z), 0.012, 0.013, 12)
    rod(m, chrome, (-0.323, 0.886, -0.157), (-0.323, 0.886, 0.157), 0.013, 0.013, 16)
    rod(m, dark, (-0.324, 0.886, -0.109), (-0.324, 0.886, 0.109), 0.016, 0.016, 16)
    return m


def rack(folder):
    m = Model("nursing-reserve-rack", folder)
    chrome, steel, enamel, dark, rubber = materials(m)
    grommet = m.material("Steel hole shadow", (0.069, 0.099, 0.107), 0.67)
    label = m.material("Warm paper shelf labels", (0.79, 0.78, 0.68), 0.84)
    stripe = m.material("Blue inventory tab", (0.11, 0.30, 0.41), 0.62)
    for x in [-0.404, 0.404]:
        for z in [-0.235, 0.235]:
            m.box(rubber, (x, 0.014, z), (0.067, 0.028, 0.063))
            m.box(enamel, (x, 0.822, z), (0.033, 1.599, 0.013))
            m.box(
                enamel,
                (x + (0.014 if x > 0 else -0.014), 0.822, z + 0.012),
                (0.009, 1.60, 0.034),
            )
            m.box(steel, (x, 1.625, z + 0.006), (0.037, 0.014, 0.032))
            for i in range(13):
                m.box(
                    grommet,
                    (x, 0.114 + i * 0.116, z + (0.008 if z > 0 else -0.008)),
                    (0.010, 0.031, 0.002),
                )
    for n, y in enumerate([0.23, 0.72, 1.28]):
        m.box(enamel, (0, y - 0.018, 0), (0.833, 0.036, 0.484))
        for z in [-0.235, 0.235]:
            m.box(dark, (0, y - 0.046, z), (0.817, 0.028, 0.014))
            m.box(steel, (0, y - 0.060, z), (0.803, 0.005, 0.020))
        for x in [-0.407, 0.407]:
            m.box(enamel, (x, y - 0.032, 0), (0.014, 0.049, 0.469))
        x = 0.17 if n != 1 else -0.17
        m.box(chrome, (x, y - 0.033, -0.248), (0.129, 0.038, 0.008))
        m.box(label, (x, y - 0.031, -0.253), (0.116, 0.026, 0.005))
        m.box(stripe, (x - 0.038, y - 0.030, -0.257), (0.026, 0.019, 0.003))
    for x in [-1, 1]:
        a = (x * 0.392, 0.379, 0.248)
        b = (-x * 0.392, 1.368, 0.248)
        rod(m, steel, a, b, 0.007, 0.007, 8)
    return m


def iv(folder):
    m = Model("nursing-iv-stand", folder)
    chrome, steel, enamel, dark, rubber = materials(m)
    glass = m.material("Blue reusable fluid sleeve", (0.29, 0.59, 0.65), 0.30)
    seam = m.material("Translucent-looking moulded seam", (0.60, 0.79, 0.78), 0.34)
    stock = m.material("Printed manufacturer strip", (0.81, 0.83, 0.73), 0.72)
    line = m.material("Milky tubing", (0.69, 0.76, 0.66), 0.39)
    circle_part(
        m,
        enamel,
        (0, 0, 0),
        [(0.100, 0.066, 0.066), (0.164, 0.072, 0.072), (0.204, 0.040, 0.040)],
        20,
    )
    for i in range(5):
        a = (i + 0.13) * 2 * pi / 5
        x, z = 0.277 * cos(a), 0.277 * sin(a)
        rod(m, enamel, (0, 0.143, 0), (x, 0.083, z), 0.025, 0.016, 12)
        wheel(m, steel, dark, rubber, x, z, 0.040, 0)
    axle(m, chrome, (0, 0.748, 0), 1, 1.125, 0.022, 20)
    axle(m, chrome, (0, 1.546, 0), 1, 0.562, 0.014, 16)
    axle(m, dark, (0, 1.289, 0), 1, 0.061, 0.031, 16)
    rod(m, dark, (0.014, 1.291, 0), (0.062, 1.291, 0), 0.008, 0.009, 10)
    for sign in [-1, 1]:
        pts = [
            (0, 1.816, 0),
            (sign * 0.097, 1.84, 0),
            (sign * 0.163, 1.835, 0),
            (sign * 0.183, 1.814, 0),
            (sign * 0.176, 1.783, 0),
            (sign * 0.155, 1.781, 0),
            (sign * 0.148, 1.793, 0),
        ]
        for a, b in pairwise(pts):
            rod(m, chrome, a, b, 0.007, 0.007, 12)
    x = 0.157
    for a, b in pairwise([(x - 0.021, 1.731, 0), (x, 1.794, 0), (x + 0.025, 1.731, 0)]):
        rod(m, seam, a, b, 0.005, 0.005, 8)
    rounded(m, seam, (x, 1.563, 0), (0.140, 0.321, 0.047), 0.019)
    rounded(m, glass, (x, 1.548, -0.006), (0.123, 0.265, 0.057), 0.023)
    m.box(stock, (x, 1.555, -0.039), (0.088, 0.079, 0.003))
    for i in range(3):
        m.box(
            enamel,
            (x - 0.006, 1.573 - i * 0.016, -0.0415),
            (0.058 - 0.009 * i, 0.004, 0.001),
        )
    axle(m, seam, (x, 1.380, 0), 1, 0.057, 0.013, 12)
    # Attached dispensing tube loops back into the pole's retaining clip.
    path = [
        (x, 1.363, 0),
        (x + 0.012, 1.231, 0.010),
        (x + 0.03, 1.002, 0.020),
        (x + 0.01, 0.845, 0.022),
        (x - 0.026, 0.789, 0.028),
        (0.065, 0.823, 0.025),
        (0.042, 0.979, 0.016),
        (0.036, 1.067, 0.012),
    ]
    for a, b in pairwise(path):
        rod(m, line, a, b, 0.0036, 0.0036, 8)
    m.box(dark, (0.024, 1.069, 0.008), (0.046, 0.025, 0.036))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    folder = parser.parse_args().output
    folder.mkdir(parents=True, exist_ok=True)
    for model in [cart(folder), rack(folder), iv(folder)]:
        model.write(folder)


if __name__ == "__main__":
    main()
