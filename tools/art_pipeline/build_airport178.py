"""Build the Prairie Air public hall kit as original metre-scale meshes.

The public face is local -Z and the grade datum is Y=0. The shuttle display
has a clear 0.488 x 0.224 m window centered at (0, 1.535, -.223). Draw the
countdown at Z=-.234 with local -X pointing to the reader's right. The bag's
grip datum is (0, .805, .086), and its rolling pivot is the center at grade.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import cos, sin
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_retail154_sales import stream
from build_transit172 import front_quad
from build_woodworks import axle
from build_workshop157_bench import enamel, finish, grain, mapped


NAVY = (24, 43, 56)
IVORY = (241, 230, 202)
BRONZE = (202, 154, 79)
DISPLAY = (0., 1.535, -.223)
GRIP = (0., .805, .086)
LIMITS = {
    "lounge-seat": (1.94, .94, 1.14),
    "information": (.97, .94, 2.25),
    "cart-bay": (1.94, .94, 1.25),
    "carry-on": (.44, .32, .84),
}


def letter(draw, message, at, size, fill=IVORY):
    draw.text(at, message, font=ImageFont.load_default(size=size), fill=fill, anchor="mm")


def lettering(folder):
    panel = Image.new("RGB", (880, 202), NAVY)
    ink = ImageDraw.Draw(panel)
    ink.rectangle((5, 5, 874, 196), outline=(129, 105, 67), width=4)
    ink.rounded_rectangle((26, 28, 200, 174), radius=15, fill=(45, 69, 82))
    ink.polygon(((51, 115), (169, 62), (130, 130), (113, 116), (51, 140)), fill=BRONZE)
    letter(ink, "PRAIRIE AIR", (533, 101), 87)
    panel.resize((1024, 256), Image.Resampling.LANCZOS).save(folder / "prairie-air.png")

    panel = Image.new("RGB", (880, 146), NAVY)
    ink = ImageDraw.Draw(panel)
    letter(ink, "NEXT SHUTTLE", (440, 75), 78, BRONZE)
    panel.resize((1024, 128), Image.Resampling.LANCZOS).save(folder / "next-shuttle.png")

    panel = Image.new("RGB", (880, 660), (226, 220, 197))
    ink = ImageDraw.Draw(panel)
    ink.rectangle((1, 1, 879, 659), outline=(107, 101, 82), width=8)
    ink.rectangle((8, 8, 871, 125), fill=NAVY)
    letter(ink, "GROUND TRANSPORT", (440, 64), 60)
    ink.rounded_rectangle((128, 175, 752, 463), radius=37, fill=(202, 205, 184))
    ink.line(((172, 327), (315, 327), (385, 274), (513, 274), (617, 327), (704, 327)),
             fill=(39, 74, 88), width=24, joint="curve")
    for x in (172, 704):
        ink.ellipse((x-20, 307, x+20, 347), fill=BRONZE, outline=NAVY, width=6)
    letter(ink, "TERMINAL", (255, 213), 35, NAVY)
    letter(ink, "TOWN", (645, 402), 35, NAVY)
    ink.line((83, 510, 797, 510), fill=(120, 115, 98), width=4)
    letter(ink, "FOLLOW SIGNS TO THE PUBLIC CURB", (440, 567), 38, NAVY)
    panel.resize((1024, 512), Image.Resampling.LANCZOS).save(folder / "ground-guide.png")

    panel = Image.new("RGB", (576, 164), NAVY)
    ink = ImageDraw.Draw(panel)
    ink.rectangle((5, 5, 570, 158), outline=BRONZE, width=5)
    letter(ink, "BAGGAGE CARTS", (287, 83), 59)
    panel.resize((512, 128), Image.Resampling.LANCZOS).save(folder / "baggage-carts.png")


def wool(x, y):
    return .43*sin(x*1.59)*cos(y*1.67) + .29*cos(x*.051+y*.071) + .18*sin(x*.17-y*.11)


def stone(x, y):
    return .26*sin(x*2.11-y*1.63) + .23*cos(x*.53+y*1.72) + .21*sin(x*2.91+y*3.41)


def polymer(x, y):
    return .42*enamel(x, y) + .31*sin(x*2.07+y*1.82) + .16*cos(x*2.83-y*2.72)


def art(folder):
    lettering(folder)
    finish(folder, "hall-oak", (153, 112, 72), grain, .21, 153, 0, 17801)
    finish(folder, "hall-wool", (71, 109, 137), wool, .18, 211, 0, 17802)
    finish(folder, "hall-navy", (48, 65, 74), enamel, .11, 137, 0, 17803)
    finish(folder, "hall-aggregate", (177, 167, 146), stone, .19, 188, 0, 17804)
    finish(folder, "bag-ribbed", (68, 107, 112), polymer, .18, 127, 0, 17805)


def common(model, *used):
    basis = {
        "chrome": ("Brushed stainless steel", (.56, .60, .62), .34, .56),
        "foot": ("Graphite rubber contact", (.047, .056, .06), .85),
        "seat-rail": ("Dark anodized frame", (.09, .12, .13), .46, .40),
        "bronze": ("Warm bronze trim", (.51, .336, .134), .39, .53),
    }
    return {name: model.material(*basis[name]) for name in used}


class Inclined:
    """Rigidly incline a cushion about its lower transverse seam."""

    def __init__(self, model, y, z, radians):
        self.model, self.y, self.z = model, y, z
        self.sine, self.cosine = sin(radians), cos(radians)

    def quad(self, material, points, *uv):
        corners = []
        for x, y, z in points:
            dy, dz = y - self.y, z - self.z
            corners.append((x, self.y + dy*self.cosine - dz*self.sine,
                            self.z + dy*self.sine + dz*self.cosine))
        self.model.quad(material, corners, *uv)


def lounge_seat(folder):
    m = Model("airport178-lounge-seat", folder)
    metal = common(m, "chrome", "seat-rail", "foot")
    chrome, rail, foot = (metal[name] for name in ("chrome", "seat-rail", "foot"))
    oak = mapped(m, "Quartered white oak", "hall-oak", metallic=0.)
    textile = mapped(m, "Blue woven wool cushions", "hall-wool", metallic=0.)
    piping = m.material("Indigo welted seams", (.070, .131, .202), .81)

    for x in (-.715, .710):
        for z in (-.219, .267):
            round_corners(m, foot, (x, .020, z), (.155, .040, .126), .021)
            rod(m, chrome, (x, .027, z), (x, .389, z*.59), .035, .039, 10)
        m.box(rail, (x, .382, .029), (.132, .081, .523))
    for z in (-.188, .231):
        round_corners(m, rail, (0, .412, z), (1.833, .074, .081), .023)

    for x in (-.51, .133):
        round_corners(m, rail, (x, .450, -.041), (.622, .045, .635), .068)
        round_corners(m, piping, (x, .483, -.048), (.627, .058, .618), .073)
        round_corners(m, textile, (x, .519, -.048), (.615, .063, .610), .082)
        back = Inclined(m, .540, .211, .169)
        round_corners(back, rail, (x, .813, .252), (.596, .520, .087), .036)
        round_corners(back, piping, (x, .831, .198), (.612, .514, .071), .032)
        round_corners(back, textile, (x, .837, .167), (.592, .489, .069), .032)
        round_corners(back, oak, (x, .816, .305), (.550, .419, .042), .018)
        rod(m, chrome, (x-.186, .393, .263), (x-.186, .755, .304), .027, .026, 10)
        rod(m, chrome, (x+.186, .393, .263), (x+.186, .755, .304), .027, .026, 10)
        m.box(piping, (x, .562, -.266), (.438, .011, .027))

    for x in (-.853, -.185, .472):
        rod(m, chrome, (x, .432, .217), (x, .704, .156), .029, .026, 9)
        rod(m, chrome, (x, .704, .156), (x, .695, -.237), .026, .025, 9)
        round_corners(m, oak, (x, .726, -.028), (.082, .039, .440), .019)
    # The shared side table has a rounded oak lip and a recessed small tray.
    for z in (-.174, .177):
        rod(m, chrome, (.699, .423, z), (.699, .576, z), .033, .028, 10)
    round_corners(m, rail, (.707, .587, -.017), (.407, .035, .452), .043)
    round_corners(m, oak, (.707, .615, -.017), (.400, .044, .441), .045)
    round_corners(m, rail, (.704, .644, .092), (.242, .018, .122), .020)
    return m


def printed(model, name, file):
    return model.material(name, (1., 1., 1.), .54, base=file)


def information(folder):
    m = Model("airport178-information", folder)
    metals = common(m, "bronze", "seat-rail")
    trim, dark = metals["bronze"], metals["seat-rail"]
    stone_mat = mapped(m, "Honed terrazzo mounting block", "hall-aggregate", metallic=0.)
    blue = mapped(m, "Porcelain navy enclosure", "hall-navy", metallic=0.)
    lens = m.material("Recessed black smoked display lens", (.010, .015, .018), .40)
    fascia = printed(m, "Enamel Prairie Air fascia", "prairie-air.png")
    status = printed(m, "Etched shuttle display legend", "next-shuttle.png")
    map_panel = printed(m, "Vitreous terminal-to-town map", "ground-guide.png")
    round_corners(m, stone_mat, (0, .059, .017), (.944, .118, .461), .074)
    round_corners(m, trim, (0, .124, .018), (.808, .023, .360), .024)
    for x in (-.351, .351):
        round_corners(m, blue, (x, .994, .058), (.108, 1.716, .200), .023)
        axle(m, trim, (x, .139, -.080), 1, .018, .023, 10)
    round_corners(m, blue, (0, 1.408, -.046), (.899, 1.466, .243), .027)
    round_corners(m, trim, (0, 2.154, -.052), (.914, .042, .309), .030)
    round_corners(m, blue, (0, 2.188, -.052), (.937, .025, .330), .023)
    m.box(dark, (0, 1.612, -.174), (.777, .444, .031))
    m.box(trim, (0, DISPLAY[1], -.200), (.555, .264, .025))
    front_quad(m, lens, DISPLAY[2], -.244, .244, 1.423, 1.647)
    front_quad(m, status, -.192, -.362, .362, 1.684, 1.792)
    front_quad(m, fascia, -.170, -.406, .406, 1.848, 2.111)
    front_quad(m, map_panel, -.170, -.385, .385, .784, 1.367)
    front_quad(m, map_panel, .079, -.385, .385, .784, 1.367, rear=True)
    for x in (-.410, .410):
        for y in (.769, 1.383, 1.828, 2.115):
            axle(m, trim, (x, y, -.171), 2, .012, .009, 8)
    return m


def caster(m, metal, x, z, radius, axle_width):
    yoke_length = radius * .93
    axle(m, metal["foot"], (x, radius, z), 0, axle_width, radius, 16)
    axle(m, metal["chrome"], (x, radius, z), 0, axle_width+.014, radius*.53, 12)
    m.box(metal["chrome"], (x, radius*1.56, z+.009),
          (axle_width+.032, yoke_length, radius*1.19))
    axle(m, metal["seat-rail"], (x, radius*2.07, z+.009), 1, .019, radius*.87, 12)


def trolley(m, metal, base_x, shift, cord):
    chrome, rail, foot = (metal[name] for name in ("chrome", "seat-rail", "foot"))
    back, nose = .231+shift, -.274+shift
    for x in (base_x-.234, base_x+.234):
        for z in (back, nose):
            caster(m, metal, x, z, .062, .048)
        rod(m, chrome, (x, .164, nose), (x, .157, back), .022, .022, 11)
        rod(m, chrome, (x, .157, back), (x, .219, .288+shift), .023, .019, 11)
        rod(m, chrome, (x, .176, nose), (base_x+(x-base_x)*.93,
                                        .995, -.324+shift), .032, .030, 12)
    for z in (nose, nose+.095, nose+.19, nose+.285, nose+.38, back):
        rod(m, chrome, (base_x-.238, .179, z), (base_x+.238, .179, z), .015, .015, 10)
    plate = (base_x, .685, -.291+shift)
    round_corners(m, rail, plate, (.390, .334, .037), .013)
    for y in (.556, .815):
        m.box(cord, (base_x, y, -.313+shift), (.350, .019, .008))
    rod(m, chrome, (base_x-.237, .985, -.324+shift),
        (base_x+.237, .985, -.324+shift), .028, .028, 12)
    rod(m, foot, (base_x-.187, .985, -.326+shift),
        (base_x+.187, .985, -.326+shift), .037, .037, 16)
    for x in (base_x-.192, base_x+.192):
        m.box(foot, (x, .188, back+.026), (.090, .078, .134))


def cart_bay(folder):
    m = Model("airport178-cart-bay", folder)
    metal = common(m, "chrome", "seat-rail", "foot")
    blue = mapped(m, "Navy loading-bay signage and grips", "hall-navy", metallic=0.)
    endcap = printed(m, "Baggage carts identification panel", "baggage-carts.png")
    rail, chrome = metal["seat-rail"], metal["chrome"]
    trolley(m, metal, -.556, -.013, blue)
    trolley(m, metal, .060, -.013, blue)
    trolley(m, metal, .060, .108, blue)
    for x in (-.884, .408, .831):
        round_corners(m, rail, (x, .019, .310), (.136, .038, .193), .025)
        rod(m, chrome, (x, .038, .307), (x, .926, .314), .035, .034, 12)
    for level in (.289, .931):
        rod(m, chrome, (-.884, level, .314), (.831, level, .314), .029, .029, 12)
    round_corners(m, blue, (.617, .928, .270), (.346, .267, .042), .014)
    front_quad(m, endcap, .247, .448, .786, .848, 1.010)
    return m


def carry_on(folder):
    m = Model("airport178-carry-on", folder)
    metal = common(m, "chrome", "foot", "seat-rail", "bronze")
    shell = mapped(m, "Petrol hard shell with molded grip ribs", "bag-ribbed", metallic=0.)
    dark, steel, trim = (metal[name] for name in ("foot", "chrome", "bronze"))
    rib = m.material("Raised protective shell ribs", (.162, .256, .270), .54, .09)
    zipper = m.material("Oxidized zipper chain", (.32, .28, .221), .46, .46)
    round_corners(m, dark, (0., .331, .014), (.417, .481, .282), .047)
    round_corners(m, shell, (0., .330, -.026), (.410, .476, .218), .047)
    round_corners(m, shell, (0., .331, .107), (.411, .468, .091), .031)
    for x in (-.153, -.077, 0., .077, .153):
        round_corners(m, rib, (x, .333, -.135), (.021, .382, .011), .004)
    for x in (-.181, .181):
        for z in (-.084, .104):
            caster(m, metal, x, z, .027, .028)
        m.box(zipper, (x, .331, .064), (.054, .379, .014))
    m.box(zipper, (0., .558, .066), (.342, .014, .014))
    for x in (-.042, .044):
        m.box(trim, (x, .574, .064), (.016, .013, .029))
    for x in (-.066, .066):
        axle(m, dark, (x, .592, GRIP[2]), 1, .039, .022, 10)
        rod(m, steel, (x, .604, GRIP[2]), (x, GRIP[1]-.013, GRIP[2]), .009, .008, 10)
    round_corners(m, dark, GRIP, (.168, .029, .039), .011)
    for x in (-.061, .061):
        m.box(rib, (x, .558, -.028), (.035, .017, .034))
    round_corners(m, dark, (0, .588, -.027), (.111, .020, .031), .009)
    m.box(trim, (.102, .485, -.142), (.066, .027, .009))
    m.box(dark, (.103, .484, -.147), (.037, .007, .006))
    return m


def configure(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Air public hall kit"
    doc["asset"]["extras"] = {"metersPerUnit": 1.0, "publicFront": "-Z"}


def inspect(path, variant):
    raw = path.read_bytes()
    length = unpack_from("<I", raw, 12)[0]
    doc, payload = json.loads(raw[20:20+length]), raw[28+length:]
    assert not any("uri" in image for image in doc.get("images", ()))
    points = []
    faces = 0
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            values = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
            points.extend(values)
            faces += doc["accessors"][primitive["indices"]]["count"] // 3
    axes = tuple(zip(*points))
    lower, upper = tuple(map(min, axes)), tuple(map(max, axes))
    width, depth, height = LIMITS[variant]
    eps = 3e-5
    assert max(abs(lower[0]), abs(upper[0])) <= width/2+eps, (path.name, lower, upper)
    assert max(abs(lower[2]), abs(upper[2])) <= depth/2+eps, (path.name, lower, upper)
    assert abs(lower[1]) < eps and upper[1] <= height+eps, (path.name, lower, upper)
    report = {
        "min": [round(x, 6) for x in lower], "max": [round(x, 6) for x in upper],
        "triangles": faces, "sha256": sha256(raw).hexdigest(),
    }
    if variant == "information":
        for x in (-.244, .244):
            for y in (1.423, 1.647):
                assert any(max(abs(a-b) for a, b in zip(point, (x, y, DISPLAY[2]))) < eps
                           for point in points)
        report["display"] = {"center": DISPLAY, "size": [.488, .224], "projection_z": -.234}
    if variant == "carry-on":
        assert any(abs(x) > .06 and abs(y-GRIP[1]) < .016 and abs(z-GRIP[2]) < .021
                   for x, y, z in points)
        for side in (-1., 1.):
            for z in (-.084, .104):
                assert any(abs(y) < eps and abs(x-side*.181) < .018 and abs(w-z) < eps
                           for x, y, w in points)
        report["grip"] = GRIP
        report["pivot"] = (0., 0., 0.)
        report["pull_direction"] = "+Z"
    return report


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    report = {}
    with TemporaryDirectory(prefix="prairie-air-hall-") as scratch:
        folder = Path(scratch)
        art(folder)
        for name, build in zip(LIMITS, (lounge_seat, information, cart_bay, carry_on), strict=True):
            model = build(folder)
            model.write(args.output, configure_scene=configure)
            report[model.name] = inspect(args.output / f"{model.name}.glb", name)
    if args.report:
        args.report.write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")


if __name__ == "__main__":
    main()
