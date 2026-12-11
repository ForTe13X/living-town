"""Original fitted guest-room refreshment cabinets and public clerical workstation."""

from argparse import ArgumentParser
from itertools import pairwise
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_focal_furniture import shell
from build_gallery_fittings import rod
from build_parlor_seating import circle_part
from court_paper import prints, records
from guest_linen import textiles
from PIL import Image, ImageDraw


def laminate(path):
    rng = Random(60271)
    image = Image.new("RGB", (320, 256), (190, 181, 155))
    d = ImageDraw.Draw(image)
    for _ in range(14500):
        x, y = rng.randrange(320), rng.randrange(256)
        color = rng.choice(
            [(204, 198, 176), (169, 159, 135), (208, 199, 181), (181, 175, 153)]
        )
        d.line((x, y, x + rng.randrange(1, 4), y + 1), fill=color)
    image.save(path / "service-laminate.jpg", quality=91)


def pull(model, metal, x, y, span):
    z = -0.315
    for side in [-1, 1]:
        a = (x + side * span, y, z)
        b = (a[0], y, z - 0.035)
        rod(model, metal, a, b, 0.007, 0.009)
    rod(model, metal, (x - span, y, z - 0.036), (x + span, y, z - 0.036), 0.009, 0.009)


def cabinet(folder, painted, drawers):
    name = ("sage" if painted else "oak") + ("-drawers" if drawers else "-doors")
    m = Model("service-counter-" + name, folder)
    wood = m.material("Oiled honey oak", (0.89, 0.82, 0.70), 0.54, base="guest-oak.jpg")
    sage = m.material("Muted green enamel", (0.305, 0.399, 0.341), 0.49)
    welt = m.material("Walnut plinth and shadow lines", (0.178, 0.125, 0.079), 0.68)
    gloss = m.material(
        "Mottled linoleum worktop", (1, 1, 1), 0.46, base="service-laminate.jpg"
    )
    brass = m.material("Burnished bronze bow handles", (0.54, 0.40, 0.22), 0.38, 0.68)
    painted_face = sage if painted else wood
    m.box(welt, (0, 0.055, 0.035), (0.934, 0.110, 0.488))
    m.box(wood, (0, 0.470, 0.009), (0.992, 0.736, 0.560))
    m.box(welt, (0, 0.466, -0.278), (0.958, 0.704, 0.019))
    for x in (-0.475, 0.475):
        m.box(painted_face, (x, 0.469, -0.291), (0.037, 0.736, 0.023))
    if drawers:
        for y, h in [(0.236, 0.221), (0.474, 0.230), (0.706, 0.196)]:
            m.box(
                painted_face, (0, y, -0.295), (0.907, h, 0.030), (0.04, 0.12, 0.96, 0.8)
            )
            pull(m, brass, 0, y + 0.029, 0.103)
    else:
        for sign in [-1, 1]:
            x = sign * 0.228
            m.box(painted_face, (x, 0.470, -0.294), (0.443, 0.666, 0.029))
            # The recessed panel and stile grain read from both ends of the fitted run.
            m.box(
                wood, (x, 0.463, -0.310), (0.350, 0.546, 0.008), (0.14, 0.02, 0.9, 0.94)
            )
            for j in [-1, 1]:
                m.box(
                    painted_face, (x + j * 0.182, 0.464, -0.316), (0.018, 0.568, 0.015)
                )
                m.box(
                    painted_face, (x, 0.464 + j * 0.283, -0.316), (0.379, 0.017, 0.015)
                )
            pull(m, brass, x - sign * 0.119, 0.717, 0.040)
    m.box(welt, (0, 0.836, 0), (0.995, 0.028, 0.632))
    # Adjacent modules share the exact same flat rim; all removable dishes sit at .895.
    m.box(gloss, (0, 0.874, 0), (1.0, 0.042, 0.656))
    m.box(painted_face, (0, 0.850, -0.315), (0.997, 0.018, 0.024))
    return m


def carafe(folder):
    m = Model("service-carafe", folder)
    cream = m.material("Oatmeal woven napkin", (0.71, 0.66, 0.53), 0.94)
    blue = m.material("Indigo woven border", (0.19, 0.30, 0.33), 0.91)
    ceramic = m.material("Ivory glazed pitcher", (0.83, 0.83, 0.71), 0.27)
    teal = m.material("Seafoam celadon bands", (0.27, 0.50, 0.47), 0.31)
    dark = m.material("Interior of jug neck", (0.19, 0.28, 0.25), 0.41)
    m.box(cream, (0, 0.005, 0), (0.342, 0.010, 0.164))
    for x in [-0.148, -0.140, 0.139, 0.147]:
        m.box(blue, (x, 0.0105, 0), (0.004, 0.001, 0.158))
    x, z = -0.01, 0.002
    profile = [
        (0.011, 0.044, 0.038),
        (0.023, 0.058, 0.051),
        (0.052, 0.065, 0.058),
        (0.14, 0.053, 0.047),
        (0.166, 0.039, 0.035),
        (0.193, 0.040, 0.036),
        (0.198, 0.046, 0.041),
        (0.191, 0.035, 0.030),
        (0.170, 0.033, 0.028),
    ]
    circle_part(m, ceramic, (x, 0, z), profile, 32)
    circle_part(m, dark, (x, 0, z), [(0.170, 0.032, 0.027), (0.171, 0.033, 0.028)], 32)
    for y, r in [(0.044, 0.064), (0.05, 0.065), (0.15, 0.046)]:
        circle_part(
            m,
            teal,
            (x, 0, z),
            [
                (y, r + 0.001, r * 0.90 + 0.001),
                (y + 0.005, r + 0.001, r * 0.90 + 0.001),
            ],
            32,
        )
    loop = [
        (0.030, 0.166, 0.00),
        (0.058, 0.179, 0.003),
        (0.080, 0.162, 0.004),
        (0.086, 0.134, 0.003),
        (0.079, 0.110, 0.002),
        (0.047, 0.094, 0.00),
    ]
    for a, b in pairwise(loop):
        rod(m, ceramic, a, b, 0.008, 0.008)
    # Open pouring lip, integral to the pitcher.
    m.quad(
        ceramic,
        [
            (x - 0.039, 0.196, -0.014),
            (x - 0.065, 0.208, -0.009),
            (x - 0.064, 0.207, 0.012),
            (x - 0.038, 0.196, 0.017),
        ],
    )
    return m


def computer(folder, screen):
    m = Model("clerical-" + ("screen" if screen else "station"), folder)
    case = m.material("Warm grey injection moulding", (0.64, 0.61, 0.50), 0.55)
    inset = m.material("Vent, key wells and shadow seals", (0.118, 0.140, 0.132), 0.61)
    steel = m.material("Muted steel", (0.40, 0.45, 0.42), 0.40, 0.66)
    ivory = m.material("Two-tone keys", (0.81, 0.77, 0.62), 0.59)
    label = m.material("Printed equipment label", (0.83, 0.78, 0.61), 0.68)
    amber = m.material("Amber power indicator", (0.69, 0.41, 0.12), 0.31)
    if screen:
        glass = m.material(
            "Phosphor field with original record index",
            (1, 1, 1),
            0.18,
            base="clerical-display.jpg",
        )
        m.materials[glass]["emissiveTexture"] = m.materials[glass][
            "pbrMetallicRoughness"
        ]["baseColorTexture"]
        m.materials[glass]["emissiveFactor"] = [0.24, 0.34, 0.20]
        shell(
            m,
            case,
            0,
            0.137,
            [
                (-0.113, 0.315, 0.239, 0.018),
                (-0.091, 0.336, 0.251, 0.023),
                (0.048, 0.320, 0.246, 0.021),
                (0.127, 0.220, 0.166, 0.023),
                (0.145, 0.201, 0.15, 0.020),
            ],
        )
        shell(
            m,
            inset,
            0,
            0.149,
            [(-0.118, 0.278, 0.193, 0.011), (-0.112, 0.288, 0.204, 0.013)],
        )
        # UV U follows the glass from the viewer's left (local +X) to right.
        m.quad(
            glass,
            [
                (0.133, 0.061, -0.119),
                (-0.133, 0.061, -0.119),
                (-0.133, 0.237, -0.119),
                (0.133, 0.237, -0.119),
            ],
        )
        for sign in [-1, 1]:
            for i in range(7):
                m.box(
                    inset,
                    (sign * 0.159, 0.146 + i * 0.009, 0.009),
                    (0.002, 0.003, 0.054),
                )
        for i in range(10):
            m.box(inset, (-0.078 + i * 0.016, 0.154, 0.146), (0.006, 0.064, 0.002))
        m.box(label, (0, 0.104, 0.146), (0.093, 0.032, 0.002))
        m.box(steel, (0, 0.101, 0.149), (0.064, 0.004, 0.001))
        m.box(amber, (0.105, 0.032, -0.114), (0.014, 0.005, 0.004))
        m.box(inset, (0.071, 0.032, -0.115), (0.032, 0.006, 0.004))
    else:
        m.box(inset, (0, 0.009, 0.018), (0.321, 0.018, 0.224))
        m.box(case, (0, 0.043, 0.018), (0.384, 0.073, 0.245))
        m.box(inset, (0.104, 0.048, -0.106), (0.114, 0.016, 0.004))
        m.box(label, (-0.122, 0.054, -0.107), (0.054, 0.012, 0.003))
        for x in [-0.149, -0.137, -0.125, -0.113]:
            m.box(inset, (x, 0.030, -0.106), (0.005, 0.008, 0.003))
        circle_part(
            m,
            case,
            (0, 0.08, 0.034),
            [(0, 0.084, 0.066), (0.016, 0.069, 0.05), (0.027, 0.062, 0.048)],
            24,
        )
        m.box(case, (0, 0.017, -0.157), (0.338, 0.034, 0.098))
        m.box(inset, (0, 0.034, -0.157), (0.316, 0.006, 0.083))
        for row in range(4):
            for col in range(13):
                x = (col - 6) * 0.023
                z = -0.191 + row * 0.021
                if row == 0 and 3 <= col <= 8:
                    continue
                m.box(ivory if col < 10 else case, (x, 0.041, z), (0.019, 0.011, 0.015))
        m.box(ivory, (-0.011, 0.041, -0.192), (0.131, 0.011, 0.014))
        # Coiled data lead lies on the table and returns to the unit.
        lead = [
            (0.142, 0.015, -0.114),
            (0.161, 0.012, -0.092),
            (0.174, 0.008, -0.035),
            (0.20, 0.006, -0.017),
            (0.194, 0.006, 0.023),
            (0.166, 0.020, 0.050),
        ]
        for a, b in pairwise(lead):
            rod(m, inset, a, b, 0.0028, 0.0028, 8)
    return m


def docket(folder):
    m = Model("clerical-docket", folder)
    leather = m.material("Oxide linen board", (0.40, 0.19, 0.12), 0.77)
    paper = m.material("Paper edges", (0.82, 0.75, 0.60), 0.90)
    form = m.material("Typed index slip", (1, 1, 1), 0.90, base="clerical-form.jpg")
    pencil = m.material("Ochre pencil lacquer", (0.66, 0.40, 0.11), 0.55)
    ferrule = m.material("Pencil ferrule", (0.47, 0.48, 0.42), 0.36, 0.56)
    m.box(leather, (0, 0.007, 0), (0.206, 0.014, 0.166))
    m.box(paper, (0.005, 0.017, 0.003), (0.183, 0.012, 0.153))
    m.quad(
        form,
        [
            (-0.085, 0.024, 0.079),
            (0.095, 0.024, 0.079),
            (0.095, 0.024, -0.070),
            (-0.085, 0.024, -0.070),
        ],
    )
    rod(m, pencil, (-0.086, 0.028, -0.039), (-0.045, 0.028, 0.070), 0.0037, 0.0037, 6)
    rod(m, ferrule, (-0.045, 0.028, 0.070), (-0.043, 0.028, 0.077), 0.0037, 0.0037, 8)
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        textiles(folder)
        laminate(folder)
        records(folder)
        for painted in [False, True]:
            for drawers in [False, True]:
                cabinet(folder, painted, drawers).write(out)
        for model in [
            carafe(folder),
            computer(folder, True),
            computer(folder, False),
            docket(folder),
        ]:
            model.write(out)
    prints(out)


if __name__ == "__main__":
    main()
