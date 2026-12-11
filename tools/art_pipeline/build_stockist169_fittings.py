"""Original industrial stockist fittings in metres. Personnel approach the front at -Z.

The two stock carriers provide clear horizontal rectangles at Y=.235 and .770.
The empty skid supports Y=.160. The ceiling batten mounts at Y=0, points down,
and includes one KHR punctual light. None of the fixtures owns inventory.
"""

from argparse import ArgumentParser
from math import cos, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_woodworks import axle, profile_box, turn
from PIL import Image, ImageDraw

DECKS = (0.235, 0.770)
OUTPUT = ROOT / "assets/kits/models"


def surface_maps(folder, name, rgb, roughness, metallic, seed):
    """Seeded stipple, drawn metal grain and scattered longitudinal wear."""
    rng = Random(seed)
    w, h = 192, 96
    diffuse = Image.new("RGB", (w, h))
    normal = Image.new("RGB", (w, h))
    arm = Image.new("RGB", (w, h))
    sample = [[rng.gauss(0.0, 1.0) for x in range(w)] for y in range(h)]
    for y in range(h):
        for x in range(w):
            v = sample[y][x]
            line = sin(y * 0.21 + 0.4 * cos(x * 0.07)) + 0.5 * sin(y * 1.5)
            grain = line * 2.7 + v * 2.1
            diffuse.putpixel((x, y), tuple(max(0, min(255, round(c + grain))) for c in rgb))
            dx = sample[y][(x - 1) % w] - sample[y][(x + 1) % w]
            dy = sample[(y + 1) % h][x] - sample[(y - 1) % h][x]
            normal.putpixel((x, y), (round(128 + dx * 2), round(128 + dy * 2), 255))
            arm.putpixel((x, y), (255, round(roughness + 2.9 * grain), metallic))
    draw = ImageDraw.Draw(diffuse)
    for _ in range(13):
        x, y = rng.randrange(w), rng.randrange(h)
        draw.line((x, y, x + rng.randrange(2, 17), y), fill=tuple(min(255, c + 14) for c in rgb))
    for suffix, im in [("base", diffuse), ("normal", normal), ("arm", arm)]:
        im.save(folder / f"{name}-{suffix}.png")


def label(folder, name, text):
    im = Image.new("RGB", (192, 42), (203, 205, 186))
    draw = ImageDraw.Draw(im)
    draw.rectangle((0, 0, 14, 41), fill=(168, 113, 45))
    draw.text((21, 6), text, fill=(35, 41, 42), font_size=21)
    im.save(folder / f"{name}.png")


def mapped(m, title, key):
    return m.material(
        title,
        (1, 1, 1),
        1,
        1,
        base=f"{key}-base.png",
        normal=f"{key}-normal.png",
        arm=f"{key}-arm.png",
    )


def top_label(m, key, x, y, z):
    carrier = m.material("Folded card holder", (0.23, 0.27, 0.27), 0.58, 0.39)
    card = m.material("Printed location card", (1, 1, 1), 0.8, base=key + ".png")
    m.box(carrier, (x, y, z), (0.294, 0.067, 0.013))
    dx, dy = 0.136, 0.028
    m.quad(
        card,
        [
            (x + dx, y - dy, z - 0.007),
            (x - dx, y - dy, z - 0.007),
            (x - dx, y + dy, z - 0.007),
            (x + dx, y + dy, z - 0.007),
        ],
    )


def cradle(folder):
    m = Model("stockist169-steel-cradle", folder)
    coated = mapped(m, "Petrol-blue structural enamel", "blue")
    ground = mapped(m, "Abraded galvanised saddle liners", "zinc")
    black = m.material("Weld toes and bearing pads", (0.11, 0.15, 0.16), 0.68, 0.38)
    ochre = m.material("Amber retainer caps", (0.76, 0.43, 0.13), 0.58, 0.18)
    for x in [-0.316, 0.316]:
        m.box(black, (x, 0.016, 0.010), (0.155, 0.032, 0.706))
        m.box(coated, (x, 0.058, 0.013), (0.092, 0.068, 0.646))
        for z in [-0.272, 0.287]:
            axle(m, ground, (x + 0.039, 0.028, z), 1, 0.008, 0.018, 8)
        # Each rear cantilever standard has visible flanges, web and return bolts.
        m.box(coated, (x, 0.574, 0.268), (0.044, 1.04, 0.068))
        for z in [0.231, 0.311]:
            m.box(coated, (x, 0.574, z), (0.082, 1.04, 0.021))
        m.box(ochre, (x, 1.098, 0.27), (0.085, 0.020, 0.102))
        for y in DECKS:
            profile_box(
                m,
                coated,
                (x - 0.035, x + 0.035),
                [(y - 0.207, 0.22), (y - 0.070, -0.249), (y - 0.040, -0.249), (y - 0.040, 0.24)],
            )
            m.box(ground, (x, y - 0.034, -0.020), (0.090, 0.036, 0.487))
            axle(m, black, (x + 0.043, y - 0.106, 0.220), 0, 0.013, 0.029, 10)
    for y in DECKS:
        # The bridge liner supports the entire 0.78 x 0.47 m stock area, including
        # short cut lengths between the struts. The stops lie beyond it.
        m.box(ground, (0, y - 0.012, 0), (0.795, 0.024, 0.487))
        m.box(black, (0, y - 0.044, -0.238), (0.813, 0.040, 0.027))
        for x in [-0.352, 0.352]:
            profile_box(
                m,
                coated,
                (x - 0.028, x + 0.028),
                [
                    (y - 0.050, -0.293),
                    (y + 0.083, -0.267),
                    (y + 0.080, -0.251),
                    (y - 0.050, -0.242),
                ],
            )
            m.box(ochre, (x, y + 0.083, -0.261), (0.057, 0.015, 0.028))
    rod(m, black, (-0.315, 0.12, 0.33), (0.315, 0.978, 0.33), 0.013, 0.013, 8)
    rod(m, black, (0.315, 0.12, 0.348), (-0.315, 0.978, 0.348), 0.013, 0.013, 8)
    top_label(m, "rounds", -0.115, 0.712, -0.261)
    return m


def dispatch(folder):
    m = Model("stockist169-dispatch", folder)
    enamel = mapped(m, "Grey-green dispatch enamel", "green")
    sheeting = mapped(m, "Galvanised pick tray", "zinc")
    black = m.material("Black folded channel", (0.11, 0.14, 0.15), 0.71, 0.23)
    amber = m.material("Shipping rail enamel", (0.70, 0.37, 0.12), 0.52, 0.21)
    ivory = m.material("Buff document envelope", (0.71, 0.64, 0.46), 0.81)
    for x in [-0.422, 0.422]:
        for z in [-0.282, 0.282]:
            m.box(black, (x, 0.014, z), (0.094, 0.028, 0.093))
            m.box(enamel, (x, 0.474, z), (0.039, 0.900, 0.051))
            m.box(sheeting, (x, 0.921, z), (0.045, 0.012, 0.054))
        # Splayed rear brace; both side webs remain outside the clear pick window.
        rod(m, enamel, (x, 0.094, 0.277), (x, 0.666, -0.277), 0.018, 0.018, 8)
    for y in DECKS:
        m.box(sheeting, (0, y - 0.014, 0), (0.818, 0.028, 0.515))
        for x in [-0.403, 0.403]:
            m.box(enamel, (x, y + 0.039, 0.007), (0.022, 0.104, 0.528))
        m.box(enamel, (0, y + 0.044, 0.258), (0.809, 0.110, 0.019))
        m.box(amber, (0, y - 0.045, -0.265), (0.850, 0.067, 0.035))
        m.box(sheeting, (0, y - 0.080, -0.258), (0.830, 0.012, 0.039))
    # A fixed docket pouch is on the back face, outside both stock rectangles.
    m.box(black, (0.141, 0.660, 0.308), (0.303, 0.171, 0.035))
    m.box(ivory, (0.14, 0.718, 0.333), (0.247, 0.075, 0.013))
    m.box(enamel, (0.14, 0.650, 0.343), (0.27, 0.084, 0.011))
    top_label(m, "dispatch", 0.143, 0.720, -0.288)
    return m


def handling_skid(folder):
    # Returnable small steel handling skid; its four fork entries are open.
    m = Model("stockist169-handling-skid", folder)
    ribs = mapped(m, "Powder-coated skid runners", "blue")
    zinc = mapped(m, "Scuffed steel loading surface", "zinc")
    for x in [-0.346, 0.0, 0.346]:
        for z in [-0.235, 0.235]:
            m.box(ribs, (x, 0.072, z), (0.084, 0.104, 0.072))
        m.box(ribs, (x, 0.014, 0), (0.092, 0.028, 0.616))
        m.box(ribs, (x, 0.134, 0), (0.080, 0.024, 0.616))
    m.box(zinc, (0, 0.153, 0), (0.858, 0.014, 0.66))
    return m


def case_textures(folder):
    rng = Random(16905)
    image = Image.new("RGB", (256, 128))
    for y in range(image.height):
        for x in range(image.width):
            sweep = y * 0.32 + 1.8 * sin(x / 63) + 0.55 * cos(x / 24 + 0.06 * y)
            grain = 5 * sin(sweep) + 3 * sin(sweep * 2.11) + 2 * sin(y * 1.85) + rng.gauss(0, 1.3)
            image.putpixel((x, y), tuple(round(c + grain) for c in (184, 150, 108)))
    image.save(folder / "case-ply.jpg", quality=94)
    ticket = Image.new("RGB", (240, 128), (207, 202, 174))
    draw = ImageDraw.Draw(ticket)
    draw.rectangle((0, 0, 239, 24), fill=(49, 68, 67))
    draw.text((8, 3), "INDUSTRIAL STORES", fill=(226, 225, 205), font_size=15)
    draw.text((8, 29), "RETURNABLE", fill=(37, 51, 48), font_size=29)
    draw.text((9, 69), "HANDLING CASE", fill=(52, 60, 56), font_size=20)
    draw.line((8, 99, 232, 99), fill=(76, 80, 68), width=2)
    for i, width in enumerate([4, 1, 2, 1, 3, 1, 1, 4, 2, 1, 3, 1, 2, 4]):
        draw.rectangle((9 + i * 5, 105, 9 + i * 5 + width, 119), fill=(50, 60, 55))
    ticket.save(folder / "case-card.png")


def cased_skid(folder):
    """Closed returnable handling case with continuous steel straps and fork shoes."""
    m = Model("stockist169-cased-skid", folder)
    panel = m.material("Rotary-cut ply veneer", (1, 1, 1), 0.72, base="case-ply.jpg")
    edge = m.material("Plywood end grain", (0.45, 0.34, 0.21), 0.81)
    frame = mapped(m, "Painted skid channels", "blue")
    zinc = mapped(m, "Galvanised catches and corner shoes", "zinc")
    band = m.material("Blued packing steel", (0.16, 0.19, 0.20), 0.40, 0.72)
    dark = m.material("Lid seal and handle recess", (0.086, 0.099, 0.096), 0.78)
    # Fork shoes run along Z and are open between their pedestals on either face.
    for x in [-0.339, 0.0, 0.339]:
        m.box(frame, (x, 0.016, 0), (0.099, 0.032, 0.715))
        for z in [-0.262, 0.262]:
            m.box(frame, (x, 0.083, z), (0.081, 0.104, 0.088))
    m.box(frame, (0, 0.151, 0), (0.865, 0.040, 0.735))
    m.box(edge, (0, 0.191, 0), (0.846, 0.039, 0.709))
    m.box(panel, (0, 0.504, 0), (0.824, 0.592, 0.686))
    # The perimeter lid rebate remains visible between the protectors.
    m.box(dark, (0, 0.807, 0), (0.838, 0.014, 0.702))
    m.box(edge, (0, 0.828, 0), (0.854, 0.031, 0.708))
    m.box(panel, (0, 0.852, 0), (0.852, 0.018, 0.706))
    for x in [-0.398, 0.398]:
        for side in [-1, 1]:
            z = side * 0.346
            m.box(frame, (x, 0.486, z), (0.036, 0.581, 0.018))
            m.box(frame, ((-0.416 if x < 0 else 0.416), 0.486, side * 0.329), (0.018, 0.581, 0.036))
            m.box(zinc, (x, 0.236, side * 0.357), (0.049, 0.063, 0.008))
            m.box(zinc, (x, 0.819, side * 0.359), (0.053, 0.070, 0.009))
    # Each steel band turns over the lid, around the base bearer, and back up.
    for x in [-0.245, 0.245]:
        for z in [-0.363, 0.363]:
            m.box(band, (x, 0.522, z), (0.033, 0.680, 0.007))
        m.box(band, (x, 0.865, 0), (0.033, 0.008, 0.731))
        m.box(band, (x, 0.177, 0), (0.033, 0.008, 0.731))
        m.box(zinc, (x, 0.477, -0.370), (0.043, 0.063, 0.008))
        m.box(band, (x, 0.477, -0.376), (0.029, 0.037, 0.005))
    # The captive pull and document pocket belong to the signed front face.
    m.box(zinc, (0, 0.424, -0.349), (0.218, 0.116, 0.012))
    m.box(dark, (0, 0.426, -0.359), (0.184, 0.083, 0.009))
    for x in [-0.073, 0.073]:
        rod(m, zinc, (x, 0.448, -0.362), (x, 0.404, -0.381), 0.010, 0.010, 10)
    rod(m, zinc, (-0.073, 0.404, -0.381), (0.073, 0.404, -0.381), 0.011, 0.011, 10)
    m.box(band, (0, 0.645, -0.350), (0.288, 0.160, 0.012))
    ticket = m.material("Returnable case shipping card", (1, 1, 1), 0.82, base="case-card.png")
    m.quad(
        ticket,
        [
            (0.135, 0.574, -0.357),
            (-0.135, 0.574, -0.357),
            (-0.135, 0.716, -0.357),
            (0.135, 0.716, -0.357),
        ],
    )
    return m


def packing_bench(folder):
    """A compact shipping bench with a roll stand and separate label dispenser."""
    m = Model("stockist169-pack-bench", folder)
    frame = mapped(m, "Cold-formed enamel legs", "blue")
    zinc = mapped(m, "Galvanised edge and guide bars", "zinc")
    top = mapped(m, "Sand laminate packing surface", "laminate")
    ply = m.material("Pressed laminate core", (0.39, 0.285, 0.15), 0.74)
    dark = m.material("Rubber soles and guide bushings", (0.09, 0.12, 0.12), 0.66)
    kraft = m.material("Unbleached packing paper", (0.66, 0.48, 0.27), 0.84)
    card = m.material("Corrugated sheets", (0.49, 0.34, 0.19), 0.86)
    seal = m.material("Paper bundling strap", (0.72, 0.68, 0.54), 0.82)
    tape = m.material("Amber packing tape", (0.71, 0.44, 0.14), 0.41)
    label_stock = m.material("Silicone label backing", (0.82, 0.82, 0.70), 0.71)
    for x in [-0.393, 0.393]:
        for z in [-0.288, 0.288]:
            m.box(dark, (x, 0.016, z), (0.104, 0.032, 0.087))
            m.box(frame, (x, 0.426, z), (0.058, 0.798, 0.055))
            m.box(zinc, (x, 0.092, z), (0.062, 0.092, 0.060))
        m.box(frame, (x, 0.806, 0), (0.065, 0.087, 0.619))
    for z in [-0.288, 0.288]:
        m.box(frame, (0, 0.824, z), (0.82, 0.073, 0.050))
    m.box(ply, (0, 0.874, 0), (0.937, 0.044, 0.723))
    m.box(top, (0, 0.898, 0), (0.941, 0.004, 0.727))
    # Packing supplies on the slung low shelf never populate the signed worktop.
    m.box(zinc, (0, 0.264, 0.064), (0.827, 0.032, 0.451))
    for z in [-0.16, 0.284]:
        m.box(frame, (0, 0.243, z), (0.83, 0.046, 0.031))
    for i in range(3):
        m.box(card, (0.115, 0.302 + i * 0.031, 0.062), (0.423, 0.030, 0.29))
    for x in [-0.010, 0.235]:
        m.box(seal, (x, 0.328, 0.062), (0.025, 0.096, 0.295))
    # An axle through the kraft-paper core rests on two rear uprights.
    for x in [-0.411, 0.178]:
        m.box(zinc, (x, 0.924, 0.31), (0.076, 0.048, 0.087))
        m.box(frame, (x, 1.076, 0.324), (0.035, 0.265, 0.043))
        axle(m, dark, (x, 1.205, 0.315), 0, 0.059, 0.043)
    axle(m, zinc, (-0.115, 1.205, 0.315), 0, 0.635, 0.017)
    roll_profile = [
        (-0.262, 0.03),
        (-0.262, 0.081),
        (-0.255, 0.087),
        (0.255, 0.087),
        (0.262, 0.081),
        (0.262, 0.03),
        (-0.262, 0.03),
    ]
    turn(m, kraft, (-0.117, 1.205, 0.315), 0, roll_profile, 28)
    # Feed the sheet over a transverse tear rail, behind the inventory rectangle.
    rod(m, zinc, (-0.41, 0.986, 0.242), (0.178, 0.986, 0.242), 0.015, 0.015, 12)
    m.quad(
        kraft,
        [
            (0.140, 1.21, 0.229),
            (-0.374, 1.21, 0.229),
            (-0.374, 0.985, 0.228),
            (0.140, 0.985, 0.228),
        ],
    )
    m.quad(
        kraft,
        [
            (0.140, 0.985, 0.228),
            (-0.374, 0.985, 0.228),
            (-0.374, 1.21, 0.229),
            (0.140, 1.21, 0.229),
        ],
    )
    # The tape dispenser shares the rear ledge. The felt brake and tear plate stay
    # at positive Z so a parcel has a full 0.74 x 0.42 m work area in front.
    m.box(dark, (0.324, 0.922, 0.299), (0.196, 0.044, 0.15))
    for x in [0.246, 0.398]:
        profile_box(
            m,
            frame,
            (x - 0.011, x + 0.011),
            [(0.943, 0.231), (0.943, 0.363), (1.106, 0.364), (1.114, 0.279), (0.992, 0.249)],
        )
    axle(m, zinc, (0.324, 1.051, 0.307), 0, 0.191, 0.020)
    turn(
        m,
        tape,
        (0.324, 1.051, 0.307),
        0,
        [(-0.053, 0.020), (-0.053, 0.064), (0.053, 0.064), (0.053, 0.020), (-0.053, 0.020)],
        20,
    )
    m.box(zinc, (0.324, 0.993, 0.237), (0.149, 0.021, 0.018))
    m.box(label_stock, (0.324, 1.002, 0.252), (0.096, 0.006, 0.038))
    top_label(m, "packing", -0.206, 0.824, -0.324)
    return m


def batten(folder):
    m = Model("stockist169-batten", folder)
    zinc = mapped(m, "Stamped steel trunk", "zinc")
    gasket = m.material("Dust seal and spring latches", (0.15, 0.18, 0.18), 0.74, 0.19)
    opal = m.material("Warm opal diffuser", (0.93, 0.91, 0.81), 0.47)
    m.materials[opal]["emissiveFactor"] = [1.0, 0.94, 0.80]
    m.materials[opal]["extensions"] = {"KHR_materials_emissive_strength": {"emissiveStrength": 6.0}}
    for x in [-0.308, 0.308]:
        m.box(zinc, (x, -0.014, 0), (0.126, 0.028, 0.111))
        m.box(gasket, (x, -0.034, 0), (0.074, 0.014, 0.084))
    profile_box(
        m,
        zinc,
        (-0.448, 0.448),
        [
            (-0.041, -0.061),
            (-0.058, -0.087),
            (-0.074, -0.082),
            (-0.074, 0.082),
            (-0.058, 0.087),
            (-0.041, 0.061),
        ],
    )
    profile_box(
        m,
        opal,
        (-0.432, 0.432),
        [
            (-0.075, -0.073),
            (-0.104, -0.061),
            (-0.115, -0.045),
            (-0.115, 0.045),
            (-0.104, 0.061),
            (-0.075, 0.073),
        ],
    )
    for x in [-0.430, 0.430]:
        m.box(gasket, (x, -0.077, 0), (0.014, 0.017, 0.157))
    return m


def batten_light(doc):
    name = "KHR_lights_punctual"
    doc["extensionsUsed"] = [name, "KHR_materials_emissive_strength"]
    doc["extensions"] = {
        name: {
            "lights": [
                {
                    "name": "Warehouse batten",
                    "type": "spot",
                    "color": [1.0, 0.940, 0.828],
                    "intensity": 7500,
                    "range": 5.0,
                    "spot": {"innerConeAngle": 0.53, "outerConeAngle": 0.94},
                }
            ]
        }
    }
    doc["nodes"][0]["children"] = [1]
    doc["nodes"].append(
        {
            "name": "Batten diffuser",
            "translation": [0.0, -0.121, 0.0],
            "rotation": [-sqrt(0.5), 0.0, 0.0, sqrt(0.5)],
            "extensions": {name: {"light": 0}},
        }
    )


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="stockist169-") as temp:
        folder = Path(temp)
        surface_maps(folder, "blue", (65, 94, 103), 165, 82, 16901)
        surface_maps(folder, "green", (112, 133, 123), 157, 65, 16902)
        surface_maps(folder, "zinc", (160, 164, 156), 120, 156, 16903)
        surface_maps(folder, "laminate", (175, 163, 137), 161, 9, 16904)
        label(folder, "packing", "PACKING")
        label(folder, "rounds", "BAR STOCK")
        label(folder, "dispatch", "DISPATCH")
        case_textures(folder)
        for build in [cradle, dispatch, handling_skid, batten, packing_bench, cased_skid]:
            build(folder).write(output, configure_scene=batten_light if build is batten else None)


if __name__ == "__main__":
    main()
