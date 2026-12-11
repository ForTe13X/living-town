"""Build the freestanding repair bench for a one-metre workshop fixture slot.

Local -Z faces the worker. The stock deck is flat at Y=0.800 m over
X [-0.310, 0.310] and Z [-0.280, 0.040]. The tool panel and fixed vise
sit behind that rectangle. Feet meet the floor at Y=0.
"""

from argparse import ArgumentParser
from math import cos, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_kitchen_wall_run import slab


def grain(x, y):
    variation = 0.68 * sin(y * 0.25 + 1.7 * sin(x * 0.045 + y * 0.029))
    variation += 0.23 * sin(y * 0.94 + 0.7 * cos(x * 0.15 - y * 0.03))
    return variation + 0.14 * cos(x * 0.04 + y * 0.055)


def enamel(x, y):
    wear = sin(x * 0.31 + 0.6 * cos(y * 0.23))
    stipple = cos(x * 0.73 - y * 0.91) * sin(x * 1.83 + y * 0.75)
    return 0.32 * wear + 0.19 * stipple


def finish(directory, name, color, material, relief, roughness, metal, seed):
    """Produce an aligned pigment, tangent-normal and packed ARM set."""
    rng = Random(seed)
    width, height = 256, 128
    base = Image.new("RGB", (width, height))
    normals = Image.new("RGB", base.size)
    packed = Image.new("RGB", base.size)
    for y in range(height):
        for x in range(width):
            value = material(x, y)
            tone = 12 * value + rng.randrange(-3, 4)
            base.putpixel((x, y), tuple(round(c + tone) for c in color))
            u = (material(x - 1, y) - material(x + 1, y)) * relief
            v = (material(x, y + 1) - material(x, y - 1)) * relief
            length = sqrt(u * u + v * v + 1)
            normals.putpixel((x, y), tuple(round(127.5 + 127.5 * c / length) for c in (u, v, 1)))
            packed.putpixel((x, y), (255, round(roughness + 12 * value), metal))
    base.save(directory / f"{name}-base.jpg", quality=92, subsampling=0)
    normals.save(directory / f"{name}-normal.png", compress_level=9)
    packed.save(directory / f"{name}-arm.png", compress_level=9)


def textures(directory):
    finish(directory, "maple", (169, 127, 83), grain, 0.26, 159, 0, 157002)
    finish(directory, "enamel", (66, 113, 111), enamel, 0.12, 151, 45, 157003)
    panel = Image.new("RGB", (320, 160), (133, 108, 76))
    rng = Random(157004)
    for y in range(panel.height):
        for x in range(panel.width):
            tone = round(4 * grain(x, y) + rng.randrange(-2, 3))
            panel.putpixel((x, y), (133 + tone, 108 + tone, 76 + tone))
    draw = ImageDraw.Draw(panel)
    for y in range(12, 159, 17):
        for x in range(12, 319, 18):
            draw.ellipse((x - 2, y, x + 2, y + 5), fill=(158, 133, 95))
            draw.ellipse((x - 2, y - 2, x + 2, y + 2), fill=(55, 46, 35))
    panel.save(directory / "perforated-hardboard.jpg", quality=92, subsampling=0)


def mapped(model, name, image, *, metallic):
    return model.material(
        name, (1., 1., 1.), 1., metallic,
        base=f"{image}-base.jpg", normal=f"{image}-normal.png", arm=f"{image}-arm.png",
    )


def bench(directory):
    model = Model("workshop157-repair-bench", directory)
    maple = mapped(model, "Oiled laminated maple", "maple", metallic=0.)
    enamel = mapped(model, "Satin blue-green powder coat", "enamel", metallic=1.)
    steel = model.material("Brushed zinc hardware", (.55, .57, .52), .50, .46)
    iron = model.material("Dark cast iron brackets", (.091, .111, .106), .66, .32)
    foot = model.material("Oil-resistant foot pads", (.052, .062, .058), .83)
    red = model.material("Oxide red handle and enamel pulls", (.49, .136, .075), .58, .12)
    board = model.material(
        "Perforated workshop hardboard", (1., 1., 1.), .79, base="perforated-hardboard.jpg",
    )

    # The drawer bank hangs from the top. Open shelf and knee clearance remain below.
    for x in (-.374, .374):
        for z in (-.270, .261):
            model.box(foot, (x, .010, z), (.132, .020, .121))
            model.box(steel, (x, .027, z), (.103, .016, .096))
            model.box(enamel, (x, .388, z), (.063, .728, .063))
        for y in (.218, .728):
            model.box(enamel, (x, y, 0.), (.062, .059, .551))
    for y in (.214, .724):
        model.box(enamel, (0., y, .261), (.770, .055, .061))
    slab(model, maple, -.368, .368, -.244, .288, .236, .268)
    model.box(iron, (0., .251, -.249), (.748, .029, .026))
    model.box(iron, (-.217, .533, -.036), (.326, .307, .468))
    for y in (.473, .592):
        model.box(enamel, (-.217, y, -.276), (.305, .108, .023))
        model.box(red, (-.217, y + .011, -.305), (.136, .019, .029))
        for x in (-.272, -.162):
            model.box(steel, (x, y + .011, -.288), (.016, .025, .031))

    # Broad deck stays uniform for stock placement. A steel wrap protects its front.
    slab(model, maple, -.463, .463, -.355, .352, .751, .800)
    model.box(steel, (0., .762, -.349), (.930, .022, .014))
    for x in (-.405, .405):
        model.box(enamel, (x, .984, .284), (.058, .418, .057))
        model.box(steel, (x, .807, .264), (.075, .018, .094))
    model.box(board, (0., 1.019, .286), (.762, .360, .025))
    model.box(enamel, (0., 1.203, .286), (.868, .032, .062))
    model.box(enamel, (0., .856, .286), (.766, .028, .062))

    # A fixed front-facing vise occupies the back-right corner of the work surface.
    model.box(iron, (.331, .816, .198), (.197, .032, .217))
    model.box(enamel, (.330, .877, .209), (.112, .095, .126))
    model.box(iron, (.330, .923, .168), (.114, .035, .069))
    model.box(steel, (.330, .946, .142), (.126, .023, .024))
    model.box(steel, (.330, .946, .195), (.126, .023, .024))
    rod(model, steel, (.270, .879, .120), (.392, .910, .120), .0075, .0075, 8)
    for x, y in ((.270, .879), (.392, .910)):
        model.box(steel, (x, y, .120), (.022, .020, .022))

    # Wall-side fixed holders have their own silhouette above the level worktop.
    saw = [(-.341, 1.072), (-.306, 1.157), (-.104, 1.136), (-.069, 1.051)]
    for (x0, y0), (x1, y1) in zip(saw, saw[1:]):
        rod(model, steel, (x0, y0, .250), (x1, y1, .250), .009, .009, 8)
    rod(model, steel, (-.341, 1.072, .250), (-.069, 1.051, .250), .004, .004, 6)
    rod(model, red, (-.337, 1.076, .248), (-.302, 1.157, .248), .018, .016, 10)
    model.box(iron, (.059, .950, .251), (.123, .026, .049))
    for x, height in ((.034, .099), (.085, .067)):
        rod(model, steel, (x, .946, .220), (x, 1.100, .220), .006, .006, 8)
        rod(model, red, (x, 1.096, .220), (x, 1.096 + height * .55, .220), .012, .011, 8)
    model.box(iron, (.229, 1.106, .253), (.123, .025, .041))
    model.box(steel, (.230, 1.130, .224), (.092, .018, .014))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="workshop-bench-") as temporary:
        directory = Path(temporary)
        textures(directory)
        bench(directory).write(output)


if __name__ == "__main__":
    main()
