"""Build original produce and repair shop parts in metres for the tract frontage.

Use Python with Pillow from any working directory:
    py -3 tools/art_pipeline/build_tract_shops.py

Meshes face negative Z. Counters, display racks and benches stand on Y=0 at
their fixture centre. Signs and pegboard use the lower edge as the Y origin.
Loose inventory is fitted by the game on the exposed surfaces.
"""

from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_bank_fittings import veneers
from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_parlor_seating import circle_part


def finish_maps(folder):
    """Enamel colour and roughness, birch grain and pressed hardboard."""
    veneers(folder)
    rng = Random(69156)
    glaze = Image.new("RGB", (256, 160))
    wear = Image.new("RGB", glaze.size)
    glaze_pixels = glaze.load()
    wear_pixels = wear.load()
    for y in range(glaze.height):
        for x in range(glaze.width):
            pitting = rng.randrange(16)
            seam = abs(sin(x * 0.054 + y / 14)) * abs(sin(y * 0.102 + x / 53))
            shade = round(5 * seam + rng.uniform(-2.6, 2.6)) - (23 if pitting == 0 else 0)
            glaze_pixels[x, y] = (235 + shade, 226 + shade, 201 + shade)
            # glTF packs ambient occlusion, roughness and metallic into RGB.
            wear_pixels[x, y] = (255, 97 + round(38 * seam) + pitting, 0)
    glaze.save(folder / "enamel.jpg", quality=94, subsampling=0)
    wear.save(folder / "enamel-arm.jpg", quality=93, subsampling=0)

    pegboard = Image.new("RGB", (256, 224))
    pixel = pegboard.load()
    for y in range(pegboard.height):
        for x in range(pegboard.width):
            shade = rng.randrange(-5, 5) + round(2 * sin(x / 34 + y / 90))
            pixel[x, y] = (189 + shade, 151 + shade, 108 + shade)
    draw = ImageDraw.Draw(pegboard)
    for y in range(10, 216, 16):
        for x in range(10, 247, 16):
            draw.ellipse((x-3, y-3, x+3, y+4), fill=(132, 96, 63))
            draw.ellipse((x-2, y-2, x+2, y+2), fill=(71, 55, 42))
            draw.line([(x-2, y+3), (x+2, y+3)], fill=(217, 176, 126))
    pegboard.save(folder / "perforated-hardboard.jpg", quality=94, subsampling=0)


def metal(m, name, rgb):
    return m.material(name, rgb, 0.47, 0.52)


def wood(m, name, rgb):
    return m.material(name, rgb, 0.59, base="quarter-cut.jpg")


def bar_pull(m, mat, x, y, z, span):
    m.box(mat, (x, y, z), (span, 0.019, 0.024))
    for end in (-1, 1):
        m.box(mat, (x + end * (span / 2 - 0.011), y, z - 0.011), (0.019, 0.026, 0.024))


def upright_panel(m, mat, cx, cy, width, height, z):
    """Map lettering or pegboard from the front so it is readable from -Z."""
    left, right = cx - width / 2, cx + width / 2
    foot, crown = cy - height / 2, cy + height / 2
    m.quad(mat, [(right, foot, z), (left, foot, z), (left, crown, z), (right, crown, z)])


def produce_counter(folder):
    m = Model("tract69-produce-counter", folder)
    pine = wood(m, "Cross-grain native pine stiles", (0.67, 0.50, 0.28))
    olive = m.material("Cooperative olive paint", (0.18, 0.29, 0.17), 0.65)
    deep = m.material("Recessed olive paint", (0.09, 0.15, 0.09), 0.72)
    apricot = m.material("Sun-faded apricot number plates", (0.81, 0.38, 0.13), 0.54)
    enamel = m.material(
        "Gently pitted cream counter enamel",
        (1.00, 1.00, 0.97),
        0.86,
        base="enamel.jpg",
        arm="enamel-arm.jpg",
    )
    cast = metal(m, "Baked iron scale", (0.13, 0.25, 0.23))
    pan = metal(m, "Tin weighing pan", (0.56, 0.57, 0.48))
    dialrim = metal(m, "Scale dial retaining ring", (0.42, 0.29, 0.14))
    dial = m.material("Cream scale dial", (0.91, 0.83, 0.59), 0.55)
    markings = m.material("Scale dial markings", (0.085, 0.09, 0.065), 0.8)

    m.box(deep, (0, 0.067, 0), (0.91, 0.134, 0.65))
    m.box(olive, (0, 0.508, 0), (0.93, 0.790, 0.706))
    m.box(deep, (0, 0.501, -0.356), (0.799, 0.599, 0.018))
    for x in (-0.425, 0.425):
        m.box(pine, (x, 0.51, -0.356), (0.058, 0.698, 0.03))
    for y in (0.185, 0.816):
        m.box(pine, (0, y, -0.36), (0.819, 0.047, 0.04))
    for i in range(8):
        m.box(olive, (-0.346 + 0.0988 * i, 0.5005, -0.367), (0.093, 0.595, 0.017))
    m.box(apricot, (0, 0.657, -0.377), (0.287, 0.026, 0.008))
    for x in [-0.224, 0.224]:
        m.box(olive, (x, 0.712, 0.362), (0.41, 0.238, 0.036))
        bar_pull(m, dialrim, x, 0.746, 0.39, 0.157)
    m.box(pine, (0, 0.899, 0), (0.978, 0.05, 0.818))
    m.box(enamel, (0, 0.931, 0), (0.974, 0.018, 0.812))

    x, z = -0.238, 0.052
    circle_part(m, cast, (x, 0.94, z), [
        (0, 0.202, 0.137), (0.016, 0.206, 0.141),
        (0.045, 0.185, 0.118), (0.077, 0.124, 0.09)
    ], 24)
    m.box(cast, (x, 1.063, z), (0.202, 0.207, 0.172))
    rod(m, dialrim, (x, 1.097, -0.006), (x, 1.097, -0.077), 0.100, 0.109, 20)
    rod(m, dial, (x, 1.097, -0.077), (x, 1.097, -0.080), 0.096, 0.096, 20)
    for i in range(7):
        a = i * pi / 6
        rod(
            m,
            markings,
            (x + 0.064*cos(a), 1.089 + 0.064*sin(a), -0.081),
            (x + 0.079*cos(a), 1.089 + 0.079*sin(a), -0.081),
            0.0035, 0.0035, 8,
        )
    rod(m, apricot, (x, 1.08, -0.084), (x + 0.031, 1.151, -0.084), 0.005, 0.002, 8)
    rod(m, cast, (x, 1.149, z), (x, 1.221, z), 0.028, 0.039, 10)
    circle_part(m, pan, (x, 0, z), [
        (1.215, 0.115, 0.094), (1.227, 0.189, 0.142),
        (1.242, 0.217, 0.156), (1.263, 0.224, 0.158)
    ], 24)
    return m


def bin_tier(m, edge, slat, y, front, back, width):
    """Open slats and a stout front lip. The deck rises toward its support."""
    for i in range(5):
        a = front + i * (back - front) / 5
        b = front + (i + 1) * (back - front) / 5 - 0.013
        low = y + (a - front) * 0.17
        high = y + (b - front) * 0.17
        half = width / 2
        m.quad(slat, [(-half, low, a), (-half, high, b), (half, high, b), (half, low, a)])
        m.quad(slat, [(-half, low - 0.024, a), (half, low - 0.024, a),
                     (half, low, a), (-half, low, a)])
    m.box(edge, (0, y + 0.025, front), (width + 0.032, 0.112, 0.04))
    back_y = y + (back - front) * 0.17
    m.box(edge, (0, back_y + 0.052, back), (width + 0.032, 0.149, 0.033))
    for x in (-width / 2, width / 2):
        rod(m, edge, (x, y + 0.052, front), (x, back_y + 0.082, back), 0.022, 0.025, 6)
    m.box(edge, (0, y + 0.045, front - 0.023), (0.188, 0.060, 0.013))


def produce_rack(folder):
    m = Model("tract69-produce-rack", folder)
    crate = wood(m, "Pine produce slats", (0.87, 0.60, 0.30))
    frame = m.material("Green painted produce rack", (0.15, 0.26, 0.13), 0.68)
    ticket = m.material("Ivory waxed label paper", (0.88, 0.78, 0.47), 0.88)
    shoe = metal(m, "Agate gray shoes", (0.15, 0.16, 0.14))
    for x in (-0.433, 0.433):
        for z, h in [(-0.32, 0.52), (0.325, 0.895)]:
            m.box(shoe, (x, 0.033, z), (0.063, 0.066, 0.090))
            m.box(frame, (x, (h + 0.038) / 2, z), (0.052, h - 0.038, 0.078))
        rod(m, frame, (x, 0.37, -0.34), (x, 0.757, 0.36), 0.025, 0.032, 8)
    m.box(frame, (0, 0.18, 0.279), (0.878, 0.060, 0.08))
    m.box(frame, (0, 0.754, 0.327), (0.878, 0.053, 0.08))
    bin_tier(m, frame, crate, 0.36, -0.382, 0.232, 0.91)
    bin_tier(m, frame, crate, 0.64, -0.088, 0.385, 0.91)
    for y, z in ((0.403, -0.412), (0.683, -0.118)):
        m.box(ticket, (0, y, z), (0.156, 0.046, 0.005))
    return m


def task_lamp(m, shade, stand, light, x, y, z):
    """A jointed repair lamp angles into the work surface from the left."""
    circle_part(m, shade, (x, y, z), [
        (0, 0.094, 0.092), (0.014, 0.099, 0.097), (0.031, 0.065, 0.064)
    ], 16)
    a, b, c = (x, y+0.024, z), (x-0.033, y+0.259, z), (x+0.123, y+0.365, z-0.028)
    rod(m, stand, a, b, 0.012, 0.010, 10)
    rod(m, stand, b, c, 0.010, 0.009, 10)
    for vx, vy, vz in (b, c):
        rod(m, shade, (vx-0.02, vy, vz), (vx+0.02, vy, vz), 0.025, 0.025, 12)
    tip = (x+0.16, y+0.287, z-0.092)
    rod(m, shade, c, tip, 0.036, 0.092, 20)
    rod(m, light, tip, (tip[0]+0.003, tip[1]-0.009, tip[2]-0.006), 0.080, 0.075, 20)


def repair_counter(folder):
    m = Model("tract69-repair-counter", folder)
    birch = wood(m, "Wide oiled birch worktop", (0.77, 0.57, 0.37))
    cabinet = m.material("Mineral blue cabinet", (0.107, 0.187, 0.275), 0.55)
    wood_edge = wood(m, "Solid blond oak edging", (0.76, 0.57, 0.33))
    shadow = m.material("Blue recessed toe kick", (0.046, 0.081, 0.116), 0.76)
    brass = metal(m, "Amber brass drawer pulls", (0.59, 0.37, 0.135))
    ochre = m.material("Mustard enamel task head", (0.67, 0.35, 0.078), 0.38)
    cast = metal(m, "Blackened lamp arm and cutting guide", (0.15, 0.19, 0.19))
    light = m.material("Warm opal task lens", (0.93, 0.69, 0.37), 0.43)
    m.materials[light]["emissiveFactor"] = [0.30, 0.19, 0.075]
    mat = m.material("Ochre binding blotter", (0.29, 0.17, 0.07), 0.92)
    ticks = m.material("Blotter calibration lines", (0.60, 0.47, 0.28), 0.81)

    for x in (-0.447, 0.447):
        m.box(cabinet, (x, 0.427, 0), (0.066, 0.836, 0.742))
        for z in (-0.331, 0.331):
            m.box(shadow, (x, 0.016, z), (0.079, 0.032, 0.080))
    m.box(cabinet, (0, 0.512, -0.343), (0.838, 0.658, 0.062))
    m.box(shadow, (0, 0.198, -0.330), (0.865, 0.11, 0.095))
    m.box(brass, (0, 0.741, -0.379), (0.338, 0.022, 0.010))
    m.box(cabinet, (-0.218, 0.459, 0.043), (0.41, 0.737, 0.578))
    for y in (0.288, 0.505, 0.723):
        m.box(cabinet, (-0.218, y, 0.342), (0.381, 0.191, 0.043))
        bar_pull(m, brass, -0.218, y + 0.033, 0.378, 0.152)
    m.box(cabinet, (0.211, 0.746, 0.023), (0.411, 0.147, 0.671))
    m.box(wood_edge, (0, 0.861, 0), (0.979, 0.045, 0.837))
    m.box(birch, (0, 0.883, 0), (0.971, 0.014, 0.824))

    # Left tool station. The ledger and removable objects fit on the right.
    task_lamp(m, ochre, cast, light, -0.346, 0.89, 0.182)
    m.box(mat, (-0.194, 0.892, -0.153), (0.39, 0.004, 0.31))
    for i in range(5):
        m.box(ticks, (-0.194, 0.896, -0.251 + 0.048*i), (0.307, 0.001, 0.0024))
    for i in range(6):
        m.box(ticks, (-0.332 + i * 0.056, 0.896, -0.153), (0.0024, 0.001, 0.245))
    m.box(cast, (-0.214, 0.906, -0.022), (0.314, 0.025, 0.033))
    m.box(brass, (-0.267, 0.917, -0.022), (0.148, 0.017, 0.019))
    return m


def repair_board(folder):
    m = Model("tract69-repair-board", folder)
    rim = wood(m, "Sealed birch pegboard frame", (0.59, 0.39, 0.23))
    panel = m.material(
        "Perforated pressed hardboard", (1, 1, 1), 0.87, base="perforated-hardboard.jpg"
    )
    steel = metal(m, "Brushed hand tools", (0.40, 0.43, 0.43))
    blue = m.material("Blue dipped handle", (0.125, 0.28, 0.41), 0.49)
    red = m.material("Red handle and spool trim", (0.54, 0.175, 0.102), 0.53)
    cord = m.material("Cream binding tape", (0.89, 0.73, 0.449), 0.84)
    for x in (-0.442, 0.442):
        m.box(rim, (x, 0.357, 0), (0.038, 0.713, 0.060))
    for y in (0.021, 0.69):
        m.box(rim, (0, y, 0), (0.916, 0.041, 0.060))
    upright_panel(m, panel, 0, 0.354, 0.856, 0.632, -0.012)
    m.box(rim, (0.032, 0.139, -0.046), (0.769, 0.057, 0.101))

    for x, y, coat in [(-0.304, 0.324, blue), (-0.163, 0.375, red)]:
        rod(m, steel, (x, y+0.055, -0.053), (x, y+0.251, -0.053), 0.010, 0.006, 8)
        rod(m, coat, (x, y, -0.053), (x, y+0.096, -0.053), 0.025, 0.020, 10)
        m.box(steel, (x, y+0.205, -0.031), (0.038, 0.011, 0.040))
    for x, y in [(0.016, 0.214), (0.115, 0.214)]:
        circle_part(m, red, (x, y, -0.059), [(0, 0.041, 0.045), (0.013, 0.041, 0.045)], 14)
        circle_part(m, cord, (x, y+0.013, -0.059), [(0, 0.035, 0.040), (0.048, 0.035, 0.04)], 14)
        circle_part(m, red, (x, y+0.061, -0.059), [(0, 0.041, 0.045), (0.01, 0.041, 0.045)], 14)
    m.box(steel, (0.308, 0.404, -0.050), (0.069, 0.321, 0.036))
    for y in (0.298, 0.35, 0.402, 0.454, 0.506):
        m.box(blue, (0.286, y, -0.072), (0.021, 0.006, 0.006))
    return m


def landing_bench(folder):
    m = Model("tract69-landing-bench", folder)
    oak = wood(m, "Weathered honey oak bench planks", (0.63, 0.405, 0.225))
    frame = metal(m, "Patinated olive bench frame", (0.13, 0.21, 0.17))
    rivet = metal(m, "Bronze slat rivets", (0.45, 0.29, 0.13))
    for x in (-0.343, 0.343):
        for z in (-0.15, 0.134):
            m.box(frame, (x, 0.011, z), (0.075, 0.022, 0.071))
            rod(m, frame, (x, 0.02, z), (x, 0.407, z * 0.79), 0.04, 0.029, 8)
        rod(m, frame, (x, 0.314, 0.122), (x, 0.858, 0.183), 0.027, 0.019, 8)
        rod(m, frame, (x, 0.379, -0.172), (x, 0.379, 0.145), 0.033, 0.033, 8)
    for z in (-0.153, -0.055, 0.043, 0.141):
        m.box(oak, (0, 0.419, z), (0.940, 0.048, 0.093))
        for x in (-0.349, 0.349):
            m.box(rivet, (x, 0.445, z), (0.018, 0.004, 0.017))
    for y, z in ((0.602, 0.147), (0.749, 0.165)):
        m.box(oak, (0, y, z), (0.922, 0.12, 0.047))
    return m


def sign_graphic(folder, kind):
    light, border, dark = {
        "produce": ((245, 229, 177), (221, 157, 83), (44, 81, 58)),
        "repair": ((232, 222, 192), (213, 154, 64), (37, 55, 79)),
    }[kind]
    label, sub = (
        ("PRODUCE", "FIELD & ROW") if kind == "produce" else ("PAPER", "RULE & REPAIR")
    )
    im = Image.new("RGB", (480, 176), dark)
    draw = ImageDraw.Draw(im)
    draw.rounded_rectangle((7, 7, 472, 168), radius=13, width=4, outline=border)
    draw.line((141, 27, 141, 151), fill=border, width=3)
    if kind == "produce":
        draw.ellipse((39, 76, 111, 135), fill=border)
        draw.polygon([(68, 81), (67, 46), (89, 34), (87, 61)], fill=light)
        draw.arc((57, 70, 94, 120), 30, 150, fill=light, width=3)
    else:
        draw.polygon([(45, 44), (93, 44), (113, 63), (113, 137), (45, 137)], fill=light)
        draw.polygon([(94, 46), (94, 65), (112, 65)], fill=border)
        for y in (82, 95, 107, 120):
            draw.line((58, y, 99, y), fill=dark, width=3)
        draw.line((54, 118, 98, 72), fill=border, width=8)
    draw.text((160, 38), label, font=ImageFont.load_default(size=54), fill=light, stroke_width=1)
    draw.text((162, 110), sub, font=ImageFont.load_default(size=24), fill=border)
    image = f"{kind}-enamel.jpg"
    im.save(folder / image, quality=94, subsampling=0)

    m = Model("tract69-" + kind + "-sign", folder)
    rail = metal(m, "Folded enamel sign body", (0.17, 0.19, 0.17))
    rim = metal(m, "Thin brass sign rim", (0.45, 0.32, 0.17))
    enamel = m.material("Screen-printed enamel face", (1, 1, 1), 0.55, base=image)
    m.box(rail, (0, 0.183, 0), (0.976, 0.366, 0.053))
    m.box(rim, (0, 0.183, -0.027), (0.965, 0.35, 0.013))
    upright_panel(m, enamel, 0, 0.183, 0.944, 0.335, -0.035)
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temporary:
        folder = Path(temporary)
        finish_maps(folder)
        for make in (produce_counter, produce_rack, repair_counter, repair_board, landing_bench):
            make(folder).write(output)
        for kind in ("produce", "repair"):
            sign_graphic(folder, kind).write(output)


if __name__ == "__main__":
    main()