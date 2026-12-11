"""Build an original period hospital transport gurney.

The origin is grade at the footprint centre. +Y is up and +Z is the head
end. The empty mattress is flat at Y=.823 metres throughout the guaranteed
support rectangle X[-.247,.247] and Z[-.782,.782].

Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_transfer85_gurney.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT, cross, subtract, unit
from build_focal_furniture import perimeter, slab
from build_gallery_fittings import rod


NAME = "transfer85-gurney"
TOP = .823


def textures(folder):
    rng = Random(198585)
    finishes = [
        ("vinyl", (288, 608), (167, 144, 111)),
        ("steel", (320, 160), (152, 158, 152)),
        ("belt", (144, 192), (97, 63, 49)),
        ("plate", (256, 112), (198, 173, 112)),
    ]
    for name, size, base in finishes:
        image = Image.new("RGB", size)
        width, height = size
        pixels = image.load()
        for y in range(height):
            for x in range(width):
                cloud = 4 * sin(x / 44 + sin(y / 76)) + 2 * cos((x + 3 * y) / 97)
                grain = rng.randrange(-4, 5)
                if name == "belt":
                    grain += 7 * sin(x * 1.7) + 4 * cos(y * 1.4)
                if name == "steel":
                    grain += 4 * sin(y * 2.3 + x / 200)
                pixels[x, y] = tuple(round(v + cloud + grain) for v in base)
        draw = ImageDraw.Draw(image)
        if name == "vinyl":
            draw.rounded_rectangle((8, 11, width - 9, height - 12), radius=19,
                                   outline=(142, 120, 89), width=2)
            for x, y in [(27, 90), (261, 337), (252, 539), (38, 581)]:
                for row in range(9):
                    old = pixels[x, y + row]
                    shade = tuple(max(0, v - 8 + row // 2) for v in old)
                    draw.line((x, y + row, x + row // 2 + 3, y + row + 1), fill=shade)
        if name == "belt":
            draw.line((8, 0, 8, height), fill=(127, 96, 69), width=2)
            draw.line((width - 9, 0, width - 9, height), fill=(127, 96, 69), width=2)
        if name == "plate":
            dark = (51, 57, 52)
            draw.rounded_rectangle((5, 5, 250, 106), radius=7, outline=dark, width=3)
            draw.text((128, 37), "TRANSPORT", font=ImageFont.load_default(size=27),
                      anchor="mm", fill=dark)
            draw.line((22, 56, 234, 56), fill=(114, 109, 79), width=2)
            draw.text((128, 79), "07", font=ImageFont.load_default(size=34),
                      anchor="mm", fill=dark)
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)


def pipe(m, mat, centres, radius, reference, sides=12):
    """Sweep a tube continuously through the bends."""
    loops = []
    for i, point in enumerate(centres):
        prev = centres[max(0, i - 1)]
        following = centres[min(len(centres) - 1, i + 1)]
        tangent = unit(subtract(following, prev))
        u = unit(cross(tangent, reference))
        v = unit(cross(tangent, u))
        loops.append([
            tuple(point[j] + radius * (u[j] * cos(tau * k / sides) +
                                       v[j] * sin(tau * k / sides)) for j in range(3))
            for k in range(sides)
        ])
    for a, b in pairwise(loops):
        for i in range(sides):
            j = (i + 1) % sides
            m.quad(mat, [a[i], a[j], b[j], b[i]])


def mattress(m, vinyl, piping):
    heights = [(.754, .521, 1.724, .054), (.770, .552, 1.760, .066),
               (.809, .551, 1.766, .066), (TOP, .523, 1.736, .059)]
    loops = [[(x, y, z) for x, z in perimeter(w, d, c)] for y, w, d, c in heights]
    for (a, b), material in zip(pairwise(loops), (piping, vinyl, piping), strict=True):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            m.quad(material, [a[i], b[i], b[j], a[j]])
    top = loops[-1]
    for i in range(0, len(top), 2):
        poly = [(0, TOP, 0), top[(i + 2) % len(top)], top[i + 1], top[i]]
        m.faces[vinyl].append([
            (p, (0, 1, 0), (1, 0, 0, -1), (p[0] / .523 + .5, p[2] / 1.736 + .5))
            for p in poly
        ])


def caster(m, steel, metal, dark, rubber, x, z, yaw):
    wheel_r = .086
    swing = -.032
    sides = 20

    def at(u, y, v):
        return (x + u * cos(yaw) + v * sin(yaw), y,
                z - u * sin(yaw) + v * cos(yaw))

    def rim(u, radius):
        return [at(u, wheel_r + radius * cos(tau * i / sides),
                   swing + radius * sin(tau * i / sides)) for i in range(sides)]

    tire = [(-.029, .056), (-.032, .071), (-.027, .083),
            (-.019, .086), (.018, .086), (.027, .082),
            (.032, .070), (.029, .055)]
    loops = [rim(u, rad) for u, rad in tire]
    for a, b in pairwise(loops):
        for i in range(sides):
            j = (i + 1) % sides
            m.quad(rubber, [a[i], a[j], b[j], b[i]])
    for direction in (-1, 1):
        hub, lip = rim(direction * .033, .050), rim(direction * .039, .039)
        for i in range(sides):
            j = (i + 1) % sides
            bevel = [hub[i], hub[j], lip[j], lip[i]]
            m.quad(steel, bevel if direction > 0 else bevel[::-1])
        for i in range(0, sides, 2):
            poly = [at(direction * .040, wheel_r, swing), lip[i], lip[i + 1], lip[(i + 2) % sides]]
            m.quad(metal, poly if direction > 0 else poly[::-1])
        rod(m, steel, at(direction * .041, .215, -.009), at(direction * .041, .098, swing),
            .012, .011, 10)
    rod(m, metal, at(-.054, .086, swing), at(.054, .086, swing), .010, .010, 10)
    rod(m, steel, at(-.046, .219, -.008), at(.046, .219, -.008), .015, .015, 12)
    rod(m, dark, (x, .213, z), (x, .254, z), .026, .025, 12)
    rod(m, metal, (x, .251, z), (x, .292, z), .021, .021, 12)
    rod(m, steel, (x, .286, z), (x, .341, z), .014, .016, 10)


def underframe(m, steel, metal, dark, rubber, enamel):
    for x in (-.208, .208):
        for z in (-.663, .663):
            caster(m, steel, metal, dark, rubber, x, z, .07 if x * z > 0 else -.15)
        pipe(m, steel, [(x, .304, -.681), (x, .330, -.623), (x, .341, -.510),
                        (x, .341, .510), (x, .330, .623), (x, .304, .681)], .017, (1, 0, 0))
    for z in (-.550, .550):
        rod(m, steel, (-.211, .342, z), (.211, .342, z), .014, .014)
        rod(m, metal, (-.246, .728, z), (.246, .728, z), .013, .013)
    for sign in (-1, 1):
        outer = sign * .190
        inner = sign * .156
        rod(m, metal, (outer, .345, -.514), (outer, .719, .501), .021, .018, 12)
        rod(m, steel, (inner, .348, .508), (inner, .721, -.482), .019, .018, 12)
        rod(m, dark, (sign * .139, .536, -.007), (sign * .211, .536, -.007), .024, .024, 12)
        for y, z in [(.345, -.514), (.345, .508), (.719, -.482), (.718, .501)]:
            m.box(steel, (sign * .182, y, z), (.077, .054, .055))
    m.box(steel, (0, .341, -.294), (.420, .035, .055))
    m.box(dark, (0, .359, -.292), (.068, .048, .060))
    m.box(steel, (0, .724, .224), (.464, .040, .057))
    m.box(dark, (0, .697, .227), (.067, .074, .065))
    pipe(m, dark, [(0, .362, -.293), (0, .400, -.243), (0, .536, .002)], .031, (1, 0, 0))
    rod(m, metal, (0, .514, -.041), (0, .664, .228), .019, .019)
    rod(m, dark, (-.226, .297, -.572), (-.245, .294, -.770), .011, .011)
    m.box(enamel, (-.247, .291, -.788), (.091, .030, .069))
    for z in (-.803, -.783, -.763):
        m.box(dark, (-.249, .308, z), (.074, .008, .007))


def grab_bars(m, steel, rubber, dark):
    for direction, height in ((-1, .850), (1, .938)):
        z = float(direction)
        pipe(m, steel, [
            (-.238, .742, z*.807), (-.236, .761, z*.864), (-.225, height-.043, z*.931),
            (-.200, height-.009, z*.954), (-.171, height, z*.958),
            (.171, height, z*.958), (.200, height-.009, z*.954),
            (.225, height-.043, z*.931), (.236, .761, z*.864), (.238, .742, z*.807),
        ], .012, (0, 1, 0))
        rod(m, rubber, (-.112, height, z*.958), (.112, height, z*.958), .015, .015, 16)
        for x in (-.117, .117):
            rod(m, dark, (x-.008, height, z*.958), (x+.008, height, z*.958), .015, .015, 12)


def rails(m, steel, dark, piping, belt, metal):
    for x in (-.300, .300):
        pipe(m, steel, [(x, .749, -.648), (x, .777, -.646), (x, .874, -.613),
                        (x, .907, -.569), (x, .918, -.522), (x, .918, .526),
                        (x, .905, .569), (x, .872, .609), (x, .777, .641), (x, .749, .644)],
             .013, (1, 0, 0))
        for z in (-.431, .004, .431):
            rod(m, steel, (x, .758, z), (x, .912, z), .009, .009)
            m.box(dark, (x, .750, z), (.028, .027, .052))
        for z in (-.280, .324):
            sign = -1 if x < 0 else 1
            m.box(piping, (sign*.277, .738, z), (.025, .028, .070))
            m.box(belt, (sign*.290, .698, z), (.009, .087, .061))
            m.box(metal, (sign*.298, .675, z), (.011, .026, .048))
            m.box(dark, (sign*.305, .675, z), (.005, .013, .027))


def build(folder):
    m = Model(NAME, folder)
    vinyl = m.material("Warm matte period vinyl", (1, 1, 1), .80, base="vinyl.jpg")
    piping = m.material("Heat-formed vinyl edge and piping", (.38, .295, .194), .69)
    steel = m.material("Satin electroplated tubing", (.56, .59, .57), .31, .71)
    metal = m.material("Brushed stainless deck and fittings", (1, 1, 1), .42, .64, base="steel.jpg")
    dark = m.material("Blackened pivot collars", (.122, .148, .141), .62, .24)
    rubber = m.material("Dark matte grips and rolling tyres", (.066, .077, .070), .87)
    belt = m.material("Stowed brown woven torso straps", (1, 1, 1), .87, base="belt.jpg")
    enamel = m.material("Faded ochre pedal and latch enamel", (.55, .40, .20), .70)
    plate = m.material("Painted transport inventory plate", (1, 1, 1), .67, base="plate.jpg")

    mattress(m, vinyl, piping)
    slab(m, metal, .755, .575, 1.792, .056, .034)
    for x in (-.281, .281):
        rod(m, steel, (x, .721, -.832), (x, .721, .832), .013, .013)
    for z in (-.868, .868):
        m.box(dark, (0, .734, z), (.451, .039, .044))
    m.box(plate, (0, .719, -.894), (.170, .057, .008))
    underframe(m, steel, metal, dark, rubber, enamel)
    rails(m, steel, dark, piping, belt, metal)
    grab_bars(m, steel, rubber, dark)
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="transfer85-gurney-") as temporary:
        folder = Path(temporary)
        textures(folder)
        build(folder).write(args.output)


if __name__ == "__main__":
    main()
