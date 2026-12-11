"""Build the original domestic bathroom fixture kit in metres.

All fixtures sit on Y=0 and have the working side on -Z. The one-cell
fixtures use the floor cell centre. The two-cell tub is centred between
its occupied cells along local X. Its tap and drain are at local -X.

Build with Python 3 and Pillow:
    py -3 tools/art_pipeline/build_domestic76_bath.py
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, hypot, sin, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_focal_furniture import perimeter
from build_parlor_seating import circle_part
from guest_bath import basin
from guest_linen import cloth


def surface_textures(folder):
    rng = Random(197685)
    finishes = [
        ("elm", (127, 89, 55), (384, 240)),
        ("linen", (107, 135, 132), (192, 256)),
        ("mirror", (125, 144, 144), (224, 240)),
        ("reed", (169, 192, 180), (192, 144)),
        ("apron", (87, 115, 104), (384, 108)),
    ]
    for name, base, size in finishes:
        image = Image.new("RGB", size)
        width, height = size
        pixels = image.load()
        for y in range(height):
            for x in range(width):
                noise = rng.randrange(-3, 4)
                if name == "elm":
                    grain = y + 2 * sin(x / 51) + sin(x / 17 + y / 49)
                    value = 9 * sin(grain / 7) + 5 * sin(grain * 2) + noise
                elif name == "linen":
                    weave = 7 * (x % 3 == 0) - 10 * (y % 4 == 0)
                    hem = 32 if 0.79 < y / height < 0.82 or 0.86 < y / height < 0.90 else 0
                    value = weave + hem + noise
                elif name == "mirror":
                    value = 22 * (1 - y / height) + 11 * sin(x / 68 + y / 105)
                elif name == "reed":
                    value = 17 * cos(tau * x / 8) + noise
                else:
                    value = 5 * sin(x / 51 + y / 29) + 3 * sin(y / 11) + noise
                pixels[x, y] = tuple(round(channel + value) for channel in base)
        if name == "apron":
            draw = ImageDraw.Draw(image)
            for x in range(54, width, 55):
                draw.line((x, 0, x, height), fill=(66, 86, 76), width=2)
                draw.line((x + 2, 0, x + 2, height), fill=(122, 145, 131))
            draw.line((0, 9, width, 9), fill=(132, 152, 137), width=2)
            draw.line((0, height - 12, width, height - 12), fill=(68, 88, 76), width=2)
        image.save(folder / f"{name}.jpg", quality=93, subsampling=0)


def glazed(model):
    return model.material("Warm ivory vitreous china", (0.86, 0.84, 0.74), 0.23)


def brushed(model):
    return model.material("Brushed yellow brass, worn at the edges", (0.65, 0.43, 0.21), 0.27, 0.58)


def metal_dark(model):
    return model.material("Dark bronze openings and fittings", (0.107, 0.089, 0.062), 0.52, 0.4)


def ring(model, mat, x, z, profiles):
    """Round a rectangular body or well with successive width/depth profiles."""
    loops = [
        [(x + u, y, z + v) for u, v in perimeter(width, depth, radius)]
        for (y, width, depth, radius) in profiles
    ]
    for a, b in pairwise(loops):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            model.quad(mat, [a[i], b[i], b[j], a[j]])
    return loops[-1]


def fill_top(model, mat, x, z, loop):
    centre = (x, loop[0][1], z)
    n = len(loop)
    for i in range(0, n, 2):
        model.quad(mat, [centre, loop[(i + 2) % n], loop[i + 1], loop[i]])


def cylinder(model, mat, x, y, z, radius, height, *, sides=12):
    circle_part(model, mat, (x, y, z), [(0, radius, radius), (height, radius, radius)], sides)


def drain(model, metal, dark, x, y, z, radius):
    cylinder(model, metal, x, y, z, radius, 0.007)
    for shift in (-0.49 * radius, 0, 0.49 * radius):
        model.box(dark, (x + shift, y + 0.007, z), (0.004, 0.002, 1.33 * radius))


def tube(model, metal, x, centres, radius):
    """Sweep a circular pipe profile through a series of Y/Z bend points."""
    loops = []
    for index, (y, z) in enumerate(centres):
        ahead = centres[min(index + 1, len(centres) - 1)]
        behind = centres[max(0, index - 1)]
        dy, dz = ahead[0] - behind[0], ahead[1] - behind[1]
        speed = hypot(dy, dz)
        loop = []
        for i in range(8):
            angle = tau * i / 8
            d = sin(angle) * radius / speed
            loop.append((x + cos(angle) * radius, y - dz * d, z + dy * d))
        loops.append(loop)
    for a, b in pairwise(loops):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            model.quad(metal, [a[i], b[i], b[j], a[j]])


def taps(model, metal, dark, x, y, z, *, reach=0.13, spacing=0.102):
    cylinder(model, metal, x, y, z, .024, .014)
    tube(model, metal, x, [(y + .008, z), (y + .108, z), (y + .131, z - .025),
                           (y + .123, z - reach + .025), (y + .095, z - reach)], .013)
    cylinder(model, metal, x, y + .072, z - reach, .017, .027)
    cylinder(model, dark, x, y + .071, z - reach, .010, .003)
    for dx in (-spacing, spacing):
        tx = x + dx
        circle_part(model, metal, (tx, y, z), [
            (0, .027, .027), (.017, .024, .024), (.046, .012, .012)
        ], 12)
        model.box(metal, (tx, y + .045, z), (.072, .014, .019))
        model.box(metal, (tx, y + .045, z), (.019, .014, .066))
        cap = ((.38, .126, .079) if dx < 0 else (.115, .217, .255))
        index = model.material("Warm or cold tap ceramic index", cap, .38)
        cylinder(model, index, tx, y + .052, z, .010, .005, sides=8)


def face(model, mat, left, right, low, high, z):
    model.quad(mat, [(right, low, z), (left, low, z),
                     (left, high, z), (right, high, z)])


def wc(folder):
    m = Model("domestic76-bath-wc", folder)
    ceramic, brass, dark = glazed(m), brushed(m), metal_dark(m)
    seat = m.material("Biscuit phenolic seat with rolled edge", (.78, .67, .48), .42)
    bowl_water = m.material("Slate reflection at bottom of bowl", (.29, .38, .36), .19)
    circle_part(m, ceramic, (0, 0, .050), [
        (0, .158, .232), (.039, .171, .242), (.087, .133, .184),
        (.208, .113, .156), (.307, .185, .207),
    ], 24)
    basin(m, ceramic, [
        (.252, .145, .170, -.077), (.322, .208, .246, -.076),
        (.406, .247, .301, -.078), (.426, .244, .298, -.078),
        (.429, .179, .230, -.081), (.376, .155, .203, -.083),
        (.333, .051, .084, -.103),
    ])
    cylinder(m, bowl_water, 0, .334, -.103, .050, .003, sides=16)
    ellipse = [(cos(tau * i / 24), sin(tau * i / 24)) for i in range(24)]
    sections = [
        (.432, .226, .283), (.453, .230, .284), (.465, .218, .271),
        (.463, .166, .226), (.444, .165, .221), (.432, .174, .224),
    ]
    loops = [[(x * rx, y, -.080 + z * rz) for x, z in ellipse] for y, rx, rz in sections]
    for a, b in pairwise([*loops, loops[0]]):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            m.quad(seat, [a[i], b[i], b[j], a[j]])
    fill_top(m, ceramic, 0, .251, ring(m, ceramic, 0, .251, [
        (.300, .388, .219, .046), (.357, .452, .240, .051),
        (.735, .445, .239, .042), (.753, .431, .225, .035),
    ]))
    lid = ring(m, ceramic, 0, .252, [
        (.751, .464, .246, .040), (.769, .473, .252, .043),
        (.794, .445, .226, .041),
    ])
    fill_top(m, ceramic, 0, .252, lid)
    for x in (-.135, .135):
        m.box(dark, (x, .447, .135), (.048, .031, .061))
        m.box(brass, (x, .461, .136), (.048, .017, .027))
    m.box(brass, (-.162, .683, .124), (.096, .018, .035))
    cylinder(m, brass, .134, 0, .312, .018, .193)
    return m


def vanity(folder):
    m = Model("domestic76-bath-vanity", folder)
    ceramic, brass, dark = glazed(m), brushed(m), metal_dark(m)
    wood = m.material("Bleached elm veneer", (1, 1, 1), .67, base="elm.jpg")
    panel = m.material("Muted celadon panel paint", (.33, .44, .38), .68)
    glass = m.material("Silvered plate mirror", (1, 1, 1), .17, .68, base="mirror.jpg")
    linen = m.material("Bordered cotton hand towel", (1, 1, 1), .96, base="linen.jpg")
    m.materials[linen]["doubleSided"] = True
    for x in (-.350, .350):
        m.box(wood, (x, .421, .017), (.053, .638, .454))
        for z in (-.177, .216):
            m.box(wood, (x, .061, z), (.064, .122, .051))
    m.box(wood, (0, .142, .025), (.682, .048, .455))
    m.box(wood, (0, .510, .024), (.682, .032, .455))
    m.box(panel, (0, .436, .236), (.650, .563, .030))
    for x in (-.164, .164):
        m.box(wood, (x, .330, -.213), (.310, .300, .033))
        m.box(panel, (x, .332, -.230), (.245, .239, .008))
        pull_x = .058 if x > 0 else -.058
        m.box(brass, (pull_x, .387, -.248), (.016, .080, .023))
    # The niche takes a spare rolled towel clear of the ceramic well.
    m.box(wood, (-.216, .546, -.049), (.138, .044, .151))
    m.box(linen, (-.210, .588, -.055), (.126, .041, .139))
    m.box(linen, (-.210, .619, -.056), (.114, .023, .135))

    deck = [
        (.744, .742, .462, .057), (.781, .811, .531, .066),
        (.811, .820, .540, .066), (.831, .799, .520, .063),
        (.829, .591, .343, .105), (.805, .552, .327, .113),
        (.734, .439, .252, .100), (.700, .288, .122, .049),
    ]
    offset = [0, 0, 0, 0, -.044, -.053, -.058, -.061]
    loops = [
        [(u, y, dz + v) for u, v in perimeter(w, d, r)]
        for (y, w, d, r), dz in zip(deck, offset, strict=True)
    ]
    for a, b in pairwise(loops):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            m.quad(ceramic, [a[i], b[i], b[j], a[j]])
    fill_top(m, ceramic, 0, offset[-1], loops[-1])
    drain(m, brass, dark, 0, .700, -.044, .028)
    m.box(ceramic, (0, .831, .230), (.562, .028, .053))
    taps(m, brass, dark, 0, .845, .218, reach=.163)

    for x in (-.301, .301):
        m.box(wood, (x, 1.264, .247), (.037, .899, .044))
    for y in (1.035, 1.700):
        m.box(wood, (0, y, .247), (.588, .030, .044))
    face(m, glass, -.282, .282, 1.050, 1.684, .224)
    for x in (.228, .365):
        m.box(brass, (x, .651, -.224), (.016, .038, .046))
    m.box(brass, (.297, .654, -.250), (.160, .014, .014))

    def hanging_towel(u, v):
        return (.226 + .142 * u + .006 * sin(v * 2.7) * sin(3 * u),
                .656 - .218 * v + .008 * sin(tau * u) * v,
                -.254 - .009 * sin(5 * tau * u) * (.3 + .7 * v))

    cloth(m, linen, hanging_towel, 12, 4)
    return m


def shower(folder):
    m = Model("domestic76-bath-shower", folder)
    ceramic, brass, dark = glazed(m), brushed(m), metal_dark(m)
    glass = m.material("Reeded shower glass", (1, 1, 1), .36, base="reed.jpg")
    m.materials[glass].update(alphaMode="BLEND", doubleSided=True)
    m.materials[glass]["pbrMetallicRoughness"]["baseColorFactor"][3] = .28
    tray = ring(m, ceramic, 0, 0, [
        (0, .784, .784, .076), (.035, .872, .872, .085),
        (.098, .880, .880, .079), (.120, .864, .864, .075),
        (.118, .764, .764, .059), (.059, .689, .689, .048),
    ])
    fill_top(m, ceramic, 0, 0, tray)
    drain(m, brass, dark, -.11, .060, .133, .045)
    for z in (-.329, .393):
        m.box(brass, (.404, 1.023, z), (.029, 1.820, .029))
    for y in (.144, 1.916):
        m.box(brass, (.404, y, .034), (.032, .034, .731))
    m.quad(glass, [(.403, .158, -.314), (.403, .158, .378),
                   (.403, 1.903, .378), (.403, 1.903, -.314)])
    cylinder(m, brass, -.020, .111, .400, .028, .035)
    tube(m, brass, -.020, [(.140, .400), (1.103, .400)], .013)
    m.box(brass, (-.020, 1.115, .402), (.260, .073, .061))
    for x in (-.106, .067):
        m.box(brass, (x, 1.119, .357), (.072, .019, .054))
        m.box(dark, (x, 1.119, .327), (.020, .022, .011))
    tube(m, brass, -.020, [
        (1.145, .401), (1.951, .401), (2.018, .379),
        (2.052, .335), (2.049, .224), (2.011, .199),
    ], .015)
    circle_part(m, brass, (-.020, 1.944, .199), [
        (0, .084, .084), (.020, .090, .090), (.042, .066, .066),
        (.064, .025, .025), (.087, .022, .022),
    ], 20)
    m.box(dark, (-.020, 1.944, .199), (.087, .005, .087))
    for y in (1.478, 1.843):
        m.box(dark, (-.020, y, .416), (.049, .025, .049))
    m.box(brass, (-.103, .969, .398), (.170, .018, .024))
    m.box(ceramic, (-.196, .995, .368), (.184, .038, .127))
    m.box(ceramic, (-.196, 1.008, .309), (.171, .017, .017))
    return m


def tub(folder):
    m = Model("domestic76-bath-tub", folder)
    ceramic, brass, dark = glazed(m), brushed(m), metal_dark(m)
    apron = m.material("Glazed sage apron tiles", (1, 1, 1), .62, base="apron.jpg")
    frame = m.material("Beaded sage apron trim", (.27, .36, .31), .66)
    inner = ring(m, ceramic, 0, 0, [
        (.071, 1.663, .696, .159), (.130, 1.717, .727, .170),
        (.449, 1.788, .794, .181), (.490, 1.800, .800, .180),
        (.512, 1.778, .776, .172), (.509, 1.531, .666, .172),
        (.479, 1.459, .612, .176), (.235, 1.260, .500, .162),
        (.162, 1.147, .412, .135), (.151, 1.116, .396, .132),
    ])
    fill_top(m, ceramic, 0, 0, inner)
    for x in (-.582, .582):
        m.box(frame, (x, .052, .016), (.116, .104, .562))
    m.box(frame, (0, .254, -.354), (1.562, .399, .069))
    face(m, apron, -.755, .755, .108, .438, -.389)
    for y in (.096, .449):
        m.box(frame, (0, y, -.383), (1.597, .020, .026))
    for x in (-.774, .774):
        m.box(frame, (x, .272, -.368), (.019, .361, .046))
    drain(m, brass, dark, -.488, .152, .006, .035)
    m.box(ceramic, (-.568, .504, .293), (.288, .032, .153))
    taps(m, brass, dark, -.565, .520, .291, reach=.160, spacing=.095)
    m.box(brass, (-.682, .375, -.007), (.026, .046, .046))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets" / "kits" / "models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="domestic76-bath-") as temporary:
        folder = Path(temporary)
        surface_textures(folder)
        for fixture in (wc, vanity, shower, tub):
            fixture(folder).write(args.output)


if __name__ == "__main__":
    main()
