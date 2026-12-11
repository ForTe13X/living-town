"""Create the independent teller joinery, two-bay office desk and records cabinet."""

from argparse import ArgumentParser
from math import pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from PIL import Image


def veneers(folder):
    rng = Random(624731)
    veneer = Image.new("RGB", (480, 224))
    p = veneer.load()
    for y in range(veneer.height):
        v = y / veneer.height
        for x in range(veneer.width):
            u = x / veneer.width
            lane = 25 * v + 0.24 * sin(5.2 * u + 9 * v) + 0.19 * sin(9 * u - 7 * v)
            cat = 11 * (0.5 + 0.5 * sin(lane * 2 * pi)) ** 7
            ray = 3 * sin(lane * 22) + 4 * sin(v * 35 + u * 1.8)
            n = round(rng.uniform(-3.5, 3.5) + ray - cat)
            p[x, y] = (200 + n, 158 + n, 105 + n)
    veneer.save(folder / "quarter-cut.jpg", quality=94)


def woods(m):
    return {
        "field": m.material(
            "Quarter-cut pale oak", (0.92, 0.87, 0.77), 0.51, base="quarter-cut.jpg"
        ),
        "desk": m.material(
            "Oiled cherry veneer", (0.64, 0.45, 0.34), 0.43, base="quarter-cut.jpg"
        ),
        "edge": m.material("Endgrain lipping", (0.37, 0.21, 0.115), 0.47),
        "pad": m.material("Cordovan counter laminate", (0.26, 0.105, 0.082), 0.38),
        "rail": m.material("Warm satin bronze rail", (0.56, 0.40, 0.21), 0.32, 0.66),
        "dark": m.material("Under-worktop reveal", (0.12, 0.092, 0.070), 0.74),
    }


def handle(m, metal, x, y, z, width, toward):
    tip = z + toward * 0.034
    for dx in [-width / 2, width / 2]:
        rod(m, metal, (x + dx, y, z), (x + dx, y, tip), 0.007, 0.009, 10)
    rod(m, metal, (x - width / 2, y, tip), (x + width / 2, y, tip), 0.009, 0.009, 12)


def teller(folder):
    # Negative Z serves customers. The shallow front ledge and lower employee writing
    # surface join right up to the seam of the neighbouring metre bay at each end.
    m = Model("bank-teller-case", folder)
    s = woods(m)
    m.box(s["dark"], (0, 0.056, 0.014), (0.997, 0.112, 0.574))
    m.box(s["field"], (0, 0.513, 0.0), (0.996, 0.794, 0.635))
    m.box(s["desk"], (0, 0.151, -0.330), (1, 0.073, 0.042))
    m.box(s["desk"], (0, 0.840, -0.330), (1, 0.066, 0.042))
    for side in [-1, 1]:
        # Framed veneer panel with an inset field. Two narrow splayed mouldings
        # and a sunken lip leave a readable relief in the player camera.
        m.box(s["desk"], (side * 0.453, 0.499, -0.328), (0.085, 0.626, 0.041))
        m.box(s["edge"], (side * 0.388, 0.489, -0.331), (0.021, 0.540, 0.028))
    for y in [0.214, 0.765]:
        m.box(s["edge"], (0, y, -0.330), (0.801, 0.023, 0.028))
    m.box(s["field"], (0, 0.491, -0.322), (0.755, 0.516, 0.014))
    # Open lower clerk top takes the keyboard and the public transfer pad takes real loose stock.
    m.box(s["desk"], (0, 0.910, 0.042), (1, 0.034, 0.709))
    m.box(s["pad"], (0, 0.937, 0.048), (1, 0.020, 0.704))
    m.box(s["edge"], (0, 0.933, -0.343), (1, 0.061, 0.151))
    m.box(s["pad"], (0, 0.977, -0.333), (1, 0.028, 0.200))
    m.box(s["rail"], (0, 0.954, -0.426), (0.999, 0.011, 0.010))
    for y, h in [(0.279, 0.217), (0.516, 0.224), (0.742, 0.181)]:
        m.box(s["desk"], (0, y, 0.324), (0.909, h, 0.028))
        handle(m, s["rail"], 0, y + 0.026, 0.339, 0.194, 1)
    return m


def office_desk(folder, pedestal):
    m = Model("bank-office-" + ("pedestal" if pedestal else "writing"), folder)
    s = woods(m)
    m.box(s["edge"], (0, 0.749, 0), (1, 0.045, 0.776))
    top = m.material(
        "Book-matched chestnut worktop",
        (0.53, 0.37, 0.30),
        0.43,
        base="quarter-cut.jpg",
    )
    m.box(top, (0, 0.781, 0), (0.993, 0.019, 0.778))
    m.box(s["rail"], (0, 0.743, -0.389), (0.997, 0.008, 0.007))
    m.box(s["desk"], (0, 0.525, 0.321), (0.931, 0.382, 0.043))
    m.box(top, (0, 0.522, 0.347), (0.767, 0.255, 0.016))
    for height in [0.373, 0.674]:
        m.box(s["edge"], (0, height, 0.351), (0.861, 0.030, 0.027))
    for edge_x in [-0.418, 0.418]:
        m.box(s["edge"], (edge_x, 0.522, 0.351), (0.030, 0.305, 0.027))
    for x in [-0.433, 0.433]:
        for z in [-0.304, 0.304]:
            m.box(s["desk"], (x, 0.380, z), (0.076, 0.691, 0.076))
            m.box(s["rail"], (x, 0.037, z), (0.081, 0.062, 0.081))
        m.box(s["edge"], (x, 0.663, 0), (0.050, 0.112, 0.575))
    if pedestal:
        m.box(s["dark"], (0.041, 0.414, 0.0), (0.658, 0.573, 0.596))
        for y, h in [(0.280, 0.241), (0.517, 0.186), (0.669, 0.089)]:
            m.box(s["desk"], (0.041, y, -0.306), (0.620, h, 0.036))
            handle(m, s["rail"], 0.041, y, -0.325, 0.128, -1)
        # Rear panel faces the public in most branch layouts.
        m.box(s["desk"], (0.041, 0.415, 0.304), (0.656, 0.570, 0.024))
    else:
        m.box(s["desk"], (0, 0.669, -0.302), (0.842, 0.099, 0.058))
        handle(m, s["rail"], 0, 0.671, -0.333, 0.125, -1)
    return m


def filing(folder):
    m = Model("bank-records-cabinet", folder)
    pale = m.material("Putty enamel", (0.62, 0.64, 0.62), 0.49, 0.22)
    gray = m.material("Recessed drawer line", (0.23, 0.27, 0.27), 0.63)
    edge = m.material("Brushed handle and card frames", (0.54, 0.54, 0.50), 0.33, 0.69)
    card = m.material("Ivory index cards", (0.90, 0.86, 0.69), 0.87)
    ink = m.material("Printed filing codes", (0.24, 0.30, 0.30), 0.78)
    m.box(gray, (0, 0.058, 0.03), (0.582, 0.116, 0.532))
    m.box(pale, (0, 0.759, 0), (0.676, 1.355, 0.636))
    m.box(gray, (0, 0.749, -0.321), (0.631, 1.278, 0.018))
    m.box(pale, (0, 1.451, -0.003), (0.683, 0.034, 0.643))
    for i in range(4):
        y = 0.282 + i * 0.314
        m.box(pale, (0, y, -0.333), (0.606, 0.291, 0.025))
        m.box(edge, (0, y + 0.054, -0.351), (0.182, 0.079, 0.014))
        m.box(card, (0, y + 0.054, -0.361), (0.151, 0.053, 0.006))
        for row in range(2):
            m.box(
                ink,
                (-0.021, y + 0.049 + row * 0.010, -0.366),
                (0.075 + 0.014 * row, 0.004, 0.002),
            )
        handle(m, edge, 0, y - 0.044, -0.348, 0.124, -1)
    return m


def pen_well(folder):
    m = Model("bank-captive-pen", folder)
    pad = m.material("Green baize and ebonite", (0.067, 0.127, 0.105), 0.77)
    bronze = m.material("Brushed brass", (0.60, 0.43, 0.22), 0.30, 0.69)
    circle_part(
        m,
        bronze,
        (0, 0, 0),
        [
            (0, 0.056, 0.056),
            (0.009, 0.064, 0.064),
            (0.019, 0.059, 0.059),
            (0.024, 0.045, 0.045),
        ],
        20,
    )
    circle_part(
        m,
        pad,
        (0, 0, 0),
        [(0.024, 0.044, 0.044), (0.029, 0.037, 0.037), (0.030, 0.0001, 0.0001)],
        20,
    )
    rod(m, pad, (0, 0.028, 0), (0.017, 0.082, 0.020), 0.022, 0.011)
    rod(m, bronze, (0.014, 0.069, 0.016), (0.040, 0.149, 0.052), 0.009, 0.006)
    rod(m, pad, (0.040, 0.149, 0.052), (0.048, 0.174, 0.061), 0.007, 0.004)
    return m


def main():
    p = ArgumentParser(description=__doc__)
    p.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = p.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as d:
        f = Path(d)
        veneers(f)
        for furniture in [
            teller(f),
            office_desk(f, True),
            office_desk(f, False),
            filing(f),
            pen_well(f),
        ]:
            furniture.write(out)


if __name__ == "__main__":
    main()
