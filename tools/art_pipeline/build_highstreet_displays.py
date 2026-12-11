"""Build signed metro shop displays in metres using the original tract materials.

The floor origin is at the centre of each fixture square, with the browse side
facing negative Z. Every labelled shelf plane is open for live inventory.
"""

from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_tract_shops import bar_pull, finish_maps, metal, upright_panel, wood


def bin_ticket(folder):
    label = Image.new("RGB", (256, 96), (239, 216, 164))
    draw = ImageDraw.Draw(label)
    draw.rounded_rectangle((7, 8, 248, 87), radius=9, outline=(117, 89, 52), width=3)
    draw.line((53, 16, 53, 79), fill=(181, 125, 61), width=3)
    draw.ellipse((19, 40, 42, 59), fill=(108, 122, 69))
    draw.line((30, 45, 41, 31), fill=(90, 110, 65), width=4)
    for y in (39, 58):
        draw.line((70, y, 226, y), fill=(173, 149, 99), width=3)
    label.save(folder / "bin-ticket.jpg", quality=92, subsampling=0)


def paper_header(folder):
    label = Image.new("RGB", (480, 140), (52, 76, 95))
    draw = ImageDraw.Draw(label)
    cream, brass = (239, 223, 178), (213, 156, 83)
    draw.rectangle((5, 5, 474, 134), outline=brass, width=4)
    draw.rectangle((14, 14, 465, 125), outline=(123, 115, 86), width=2)
    draw.polygon([(35, 42), (94, 42), (111, 62), (111, 106), (35, 106)], fill=cream)
    draw.polygon([(94, 42), (94, 62), (111, 62)], fill=brass)
    for y in (70, 81, 92):
        draw.line((46, y, 100, y), fill=(81, 97, 108), width=3)
    draw.text((134, 22), "PAPER & TOOLS", font=ImageFont.load_default(size=38), fill=cream)
    draw.text((136, 82), "Stationery and small parts", font=ImageFont.load_default(size=22), fill=brass)
    label.save(folder / "paper-header.jpg", quality=93, subsampling=0)


def produce_island(folder):
    m = Model("highstreet70-produce-island", folder)
    olive = m.material(
        "Olive baked enamel", (0.17, 0.31, 0.19), 0.79, base="enamel.jpg", arm="enamel-arm.jpg"
    )
    apron = m.material("Olive shadow brackets", (0.089, 0.16, 0.11), 0.70)
    oak = wood(m, "Raw pine slats and end grain", (0.79, 0.57, 0.32))
    chalk = m.material("Cream apron trim", (0.83, 0.65, 0.39), 0.69)
    rubber = m.material("Rubber caster tread", (0.087, 0.095, 0.079), 0.86)
    iron = metal(m, "Zinc caster pins", (0.38, 0.39, 0.32))
    ticket = m.material("Printed bin ticket", (1, 1, 1), 0.85, base="bin-ticket.jpg")

    for x in (-0.397, 0.397):
        for z in (-0.309, 0.309):
            rod(m, rubber, (x-0.029, 0.052, z), (x+0.029, 0.052, z), 0.052, 0.052, 20)
            rod(m, iron, (x-0.036, 0.052, z), (x+0.036, 0.052, z), 0.023, 0.023, 10)
            m.box(olive, (x, 0.307, z), (0.057, 0.435, 0.078))
            m.box(apron, (x, 0.133, z), (0.081, 0.071, 0.086))
        m.box(apron, (x, 0.197, 0), (0.066, 0.052, 0.612))
        rod(m, olive, (x, 0.203, -0.306), (x, 0.451, 0.306), 0.016, 0.016, 8)
    m.box(olive, (0, 0.20, 0), (0.824, 0.046, 0.081))

    # Two flush, equally accessible 0.76 by 0.25 metre live stock bands.
    for z in (-0.17, 0.17):
        m.box(apron, (0, 0.503, z), (0.926, 0.056, 0.364))
        for x in (-0.367, -0.262, -0.157, -0.052, 0.052, 0.157, 0.262, 0.367):
            m.box(oak, (x, 0.54, z), (0.102, 0.024, 0.296))
    for face in (-1, 1):
        m.box(olive, (0, 0.551, 0.343*face), (0.936, 0.066, 0.076))
        m.box(chalk, (0, 0.539, 0.383*face), (0.864, 0.019, 0.008))
    for x in (-0.439, 0.439):
        m.box(olive, (x, 0.575, 0), (0.066, 0.124, 0.748))
        m.box(chalk, (x, 0.613, 0), (0.069, 0.026, 0.747))

    # The raised divider stays completely between both usable stock bands.
    m.box(olive, (0, 0.600, 0), (0.857, 0.101, 0.061))
    m.box(oak, (0, 0.657, 0), (0.871, 0.026, 0.079))
    for x in (-0.202, 0.202):
        m.box(chalk, (x, 0.609, -0.038), (0.178, 0.064, 0.018))
        upright_panel(m, ticket, x, 0.609, 0.163, 0.054, -0.050)
    return m


def stationery_pier(folder):
    m = Model("highstreet70-stationery-pier", folder)
    ink = m.material(
        "Faded blue enamel", (0.15, 0.25, 0.35), 0.77, base="enamel.jpg", arm="enamel-arm.jpg"
    )
    shadow = m.material("Ink-blue recessed door paint", (0.073, 0.131, 0.203), 0.72)
    birch = wood(m, "Oiled birch shelves", (0.83, 0.63, 0.39))
    backing = m.material("Warm perforated liner", (0.9, 0.82, 0.70), 0.83, base="perforated-hardboard.jpg")
    brass = metal(m, "Brushed brass front lips", (0.71, 0.52, 0.29))
    header = m.material("Baked blue paper department sign", (1, 1, 1), 0.75, base="paper-header.jpg")

    m.box(shadow, (0, 0.045, -0.03), (0.854, 0.09, 0.476))
    m.box(ink, (0, 0.164, -0.025), (0.873, 0.169, 0.461))
    for x in (-0.215, 0.215):
        m.box(shadow, (x, 0.165, -0.258), (0.391, 0.129, 0.018))
        bar_pull(m, brass, x, 0.188, -0.276, 0.103)
    m.box(backing, (0, 0.705, 0.183), (0.827, 1.010, 0.056))
    for x in (-0.426, 0.426):
        m.box(ink, (x, 0.727, 0.171), (0.051, 0.947, 0.089))
        # Thin open uprights make the merchandise read as a block, with visible sides.
        m.box(ink, (x, 0.723, -0.212), (0.050, 0.948, 0.048))
        for y in (0.310, 0.610, 0.910):
            m.box(birch, (x, y-0.042, -0.010), (0.050, 0.047, 0.405))

    # Planar finished faces at these exact three heights are the inventory supports.
    for y in (0.310, 0.610, 0.910):
        m.box(birch, (0, y-0.018, -0.021), (0.842, 0.036, 0.409))
        m.box(brass, (0, y-0.014, -0.231), (0.818, 0.029, 0.016))

    m.box(ink, (0, 1.113, 0.170), (0.913, 0.201, 0.145))
    m.box(brass, (0, 1.109, 0.090), (0.891, 0.184, 0.019))
    upright_panel(m, header, 0, 1.109, 0.861, 0.166, 0.079)
    m.box(birch, (0, 1.222, 0.147), (0.926, 0.016, 0.126))
    return m


def repair_display(folder):
    m = Model("highstreet70-repair-display", folder)
    ink = m.material(
        "Slate blue powder coat", (0.127, 0.241, 0.36), 0.77, base="enamel.jpg", arm="enamel-arm.jpg"
    )
    worn = wood(m, "Rubbed golden hardwood", (0.76, 0.57, 0.34))
    top = wood(m, "Pale waxed bench", (0.86, 0.72, 0.48))
    bronze = metal(m, "Dark brass fittings", (0.57, 0.40, 0.22))
    shadow = m.material("Drawer channels", (0.078, 0.133, 0.175), 0.72)
    pads = m.material("Soft rubber floor pads", (0.096, 0.111, 0.104), 0.88)
    steel = metal(m, "Hardened vise jaws", (0.43, 0.45, 0.43))

    for x in (-0.415, 0.415):
        for z in (-0.236, 0.232):
            m.box(pads, (x, 0.018, z), (0.092, 0.036, 0.103))
            m.box(ink, (x, 0.376, z), (0.058, 0.678, 0.071))
        rod(m, ink, (x, 0.251, -0.236), (x, 0.600, 0.232), 0.014, 0.017, 8)
        m.box(ink, (x, 0.278, 0), (0.055, 0.047, 0.492))

    # A shallow, open front shelf, with enclosed repair drawers behind it.
    m.box(worn, (0, 0.31, -0.044), (0.823, 0.042, 0.343))
    m.box(bronze, (0, 0.312, -0.222), (0.820, 0.028, 0.018))
    m.box(shadow, (0, 0.506, 0.214), (0.827, 0.333, 0.101))
    for x in (-0.204, 0.204):
        for y in (0.455, 0.588):
            m.box(ink, (x, y, 0.141), (0.390, 0.118, 0.048))
            bar_pull(m, bronze, x, y + 0.016, 0.102, 0.112)

    # The top is an uninterrupted clear plane, including the scene's browse side.
    m.box(worn, (0, 0.723, 0), (0.928, 0.056, 0.566))
    m.box(top, (0, 0.754, 0), (0.924, 0.024, 0.560))
    m.box(bronze, (0, 0.707, -0.287), (0.886, 0.019, 0.011))

    # A bolted vise sits behind the clear working rectangle.
    m.box(ink, (0.314, 0.775, 0.225), (0.219, 0.018, 0.084))
    rod(m, steel, (0.207, 0.805, 0.224), (0.445, 0.805, 0.224), 0.013, 0.013, 10)
    rod(m, bronze, (0.439, 0.805, 0.224), (0.439, 0.841, 0.256), 0.009, 0.009, 8)
    m.box(ink, (0.235, 0.81, 0.225), (0.079, 0.058, 0.069))
    m.box(ink, (0.373, 0.81, 0.225), (0.069, 0.058, 0.069))
    for x in (0.272, 0.342):
        m.box(steel, (x, 0.840, 0.225), (0.014, 0.014, 0.068))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as temporary:
        textures = Path(temporary)
        finish_maps(textures)
        bin_ticket(textures)
        paper_header(textures)
        for make in (produce_island, stationery_pier, repair_display):
            make(textures).write(output)


if __name__ == "__main__":
    main()
