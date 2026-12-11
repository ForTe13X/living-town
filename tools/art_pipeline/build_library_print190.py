"""Build original, metre-scale print-room fixtures with self-contained finishes.

Ground units face -Z, and the plaque mounts from its bottom center on z=0.
"""

from argparse import ArgumentParser
import json
from math import cos, sin
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_retail154_sales import clip, front_card, horizontal_area, stream
from build_transit177 import inspect
from build_workshop157_bench import enamel, finish, grain, mapped


OUTPUT_Y = .830
OUTPUT_Z = -.045
OUTPUT_SIZE = (.580, .420)
COPIER_LAMP = (.238, 1.201, -.308)
SCAN_TRACK = (0., 1.214, -.068)
INK = (32, 50, 58)
VELLUM = (230, 224, 198)
ACCENT = (170, 116, 52)
BLUE = (46, 82, 90)
STOCK = (("letter", "LETTER", "8.5 x 11", (.220, .285)),
         ("legal", "LEGAL", "8.5 x 14", (.220, .361)),
         ("ledger", "LEDGER", "11 x 17", (.285, .438)))


def type_at(draw, text, at, size, color, anchor="la"):
    draw.text(at, text, font=ImageFont.load_default(size=size), fill=color, anchor=anchor)


def save_art(folder, name, image, size):
    image.resize(size, Image.Resampling.LANCZOS).save(folder / f"{name}.png")


def graphics(folder):
    for name, title in (("order", "COPY ORDERS"), ("pickup", "PICK UP COPIES"),
                        ("engine", "GLEN / M-24"), ("ticket", "Paper and originals")):
        panel = Image.new("RGB", (448, 96), INK)
        draw = ImageDraw.Draw(panel)
        draw.line((11, 79, 436, 79), fill=ACCENT, width=3)
        type_at(draw, title, (224, 45), 47 if name in ("order", "pickup") else 37, VELLUM, "mm")
        save_art(folder, name, panel, (512, 128))

    form = Image.new("RGB", (300, 400), VELLUM)
    draw = ImageDraw.Draw(form)
    draw.rectangle((24, 32, 277, 80), fill=BLUE)
    type_at(draw, "COPY REQUEST", (148, 53), 29, VELLUM, "mm")
    for index, field in enumerate(("Name", "Pages", "Sets", "Paper size", "Ready by")):
        y = 112 + 45 * index
        type_at(draw, field, (28, y), 20, INK)
        draw.line((113, y + 21, 270, y + 21), fill=(112, 120, 116), width=2)
    for x in (42, 108, 174, 240):
        draw.rectangle((x, 347, x + 14, 361), outline=BLUE, width=2)
    save_art(folder, "form", form, (256, 512))

    guide = Image.new("RGB", (288, 400), (235, 230, 203))
    draw = ImageDraw.Draw(guide)
    draw.rectangle((16, 15, 270, 94), fill=(48, 100, 67))
    type_at(draw, "READ NEXT", (144, 53), 41, (239, 228, 175), "mm")
    draw.polygon(((37, 254), (116, 115), (153, 159), (197, 107), (251, 253)),
                 fill=(143, 154, 110))
    draw.polygon(((33, 264), (94, 219), (202, 242), (252, 196), (250, 276), (36, 291)),
                 fill=(72, 123, 119))
    draw.line((25, 322, 263, 322), fill=ACCENT, width=3)
    type_at(draw, "A local reading guide", (144, 351), 26, INK, "mm")
    save_art(folder, "guide", guide, (256, 512))

    for key, title, dimensions, _ in STOCK:
        paper = Image.new("RGB", (192, 80), VELLUM)
        draw = ImageDraw.Draw(paper)
        color = {"letter": BLUE, "legal": (131, 86, 53), "ledger": (89, 103, 68)}[key]
        draw.rectangle((0, 0, 192, 46), fill=color)
        type_at(draw, title, (95, 24), 36, VELLUM, "mm")
        type_at(draw, dimensions, (95, 62), 27, INK, "mm")
        save_art(folder, f"stock-{key}", paper, (256, 128))

    lcd = Image.new("RGB", (320, 96), (158, 177, 128))
    draw = ImageDraw.Draw(lcd)
    draw.rectangle((0, 0, 320, 95), outline=(72, 96, 63), width=6)
    type_at(draw, "1  /  100%", (20, 20), 38, (43, 70, 44))
    for x in range(25, 282, 24):
        draw.rectangle((x, 72, x + 15, 77), fill=(75, 107, 79))
    save_art(folder, "lcd", lcd, (256, 64))

    sign = Image.new("RGB", (640, 180), BLUE)
    draw = ImageDraw.Draw(sign)
    draw.rectangle((10, 10, 629, 169), outline=VELLUM, width=4)
    draw.rectangle((28, 27, 144, 153), fill=INK)
    draw.polygon(((48, 61), (102, 61), (121, 79), (121, 127), (48, 127)), fill=ACCENT)
    draw.polygon(((58, 49), (111, 49), (129, 65), (129, 114), (58, 114)), fill=VELLUM)
    for y in (75, 87, 99):
        draw.line((70, y, 114, y), fill=BLUE, width=3)
    type_at(draw, "PRINT & COPY", (386, 85), 66, VELLUM, "mm")
    draw.line((173, 131, 592, 131), fill=ACCENT, width=5)
    save_art(folder, "sign", sign, (512, 128))


def maple_grain(x, y):
    return .60 * grain(x, y)


def paper_fiber(x, y):
    return .14 * cos(.14*x + .81*y) * sin(.57*x - .13*y) + .10 * cos(1.14*y - .093*x)


def materials(folder):
    finish(folder, "maple", (146, 104, 63), maple_grain, .15, 160, 0, 19001)
    finish(folder, "abs", (202, 194, 164), enamel, .15, 147, 0, 19002)
    finish(folder, "slate", (65, 94, 99), enamel, .125, 154, 0, 19003)
    finish(folder, "kraft", (157, 115, 70), paper_fiber, .10, 203, 0, 19004)


def sheet(model, name, y, x, z, width, depth):
    model.quad(name, ((x+width/2, y, z-depth/2), (x-width/2, y, z-depth/2),
                      (x-width/2, y, z+depth/2), (x+width/2, y, z+depth/2)))


def decal(model, role):
    return model.material(role, (1, 1, 1), .69, base=f"{role}.png")


def phone(model, dark, rubber, linen, x, z, top):
    round_corners(model, dark, (x, top+.022, z), (.236, .044, .173), .017)
    round_corners(model, rubber, (x, top+.048, z+.045), (.227, .019, .061), .009)
    round_corners(model, dark, (x, top+.062, z+.045), (.205, .034, .044), .010)
    for end in (-.090, .090):
        round_corners(model, dark, (x+end, top+.055, z+.038), (.067, .046, .074), .017)
        for slot in (-.013, 0, .013):
            model.box(rubber, (x+end, top+.079, z+.040+slot), (.033, .002, .004))
    for row in range(3):
        for col in range(4):
            model.box(linen, (x+(col-1.5)*.027, top+.045, z-.060+row*.020),
                      (.019, .007, .013))
    points = [(x+.110, top+.025, z+.049)]
    for i in range(16):
        t = i * .99
        points.append((x+.126 + .026*sin(i*.21), top+.015+.006*cos(t),
                       z+.060+i*.005+.003*sin(t)))
    for a, b in zip(points, points[1:]):
        rod(model, rubber, a, b, .0038, .0038, 7)


def copy_desk(folder):
    m = Model("print190-copy-desk", folder)
    wood = mapped(m, "Warm maple veneer with visible edge grain", "maple", metallic=0)
    top = mapped(m, "Blue-grey copy desk worktop laminate", "slate", metallic=0)
    dark = m.material("Dark ink handset and plinth", (.037, .059, .064), .61)
    ribbon = m.material("Dark rubber handset cradle", (.028, .031, .026), .84)
    linen = m.material("Cream ivory phone keys and paper edge", (.63, .58, .41), .66)
    clip_metal = m.material("Satin nickel spring clip", (.32, .33, .29), .46, .64)
    board = m.material("Clipboard phenolic fiberboard", (.31, .124, .062), .77)
    header = decal(m, "order")
    form = decal(m, "form")
    for x in (-.326, .326):
        round_corners(m, dark, (x, .035, 0), (.112, .070, .598), .011)
        m.box(wood, (x, .474, .020), (.107, .827, .563))
    m.box(wood, (0, .579, .186), (.620, .604, .058))
    m.box(wood, (0, .794, -.273), (.671, .170, .047))
    m.box(dark, (0, .803, -.299), (.451, .092, .012))
    front_card(m, header, 0, .803, -.307, .433, .078)
    round_corners(m, top, (0, .903, 0), (.878, .052, .714), .025)
    surface = .929
    round_corners(m, board, (-.183, surface+.006, -.062), (.258, .012, .342), .012)
    m.box(linen, (-.183, surface+.014, -.081), (.215, .004, .280))
    sheet(m, form, surface+.0165, -.183, -.081, .214, .279)
    round_corners(m, clip_metal, (-.183, surface+.026, .086), (.110, .022, .034), .005)
    phone(m, dark, ribbon, linen, .218, .073, surface)
    m.box(board, (-.013, surface+.006, -.072), (.011, .012, .149))
    m.box(clip_metal, (-.013, surface+.006, -.152), (.007, .009, .012))
    return m


def copier(folder):
    m = Model("print190-copier", folder)
    skin = mapped(m, "Original ivory molded ABS housing", "abs", metallic=0)
    slate = mapped(m, "Blue-grey sheet guides and operation bezel", "slate", metallic=0)
    dark = m.material("Feed slot graphite", (.033, .040, .036), .70)
    under = m.material("Charcoal internal rails", (.055, .067, .063), .77)
    rim = m.material("Off-white scanner lid edge", (.57, .58, .50), .48)
    glass = m.material("Tinted scanner platen seam", (.061, .112, .106), .26, .18)
    buttons = m.material("Quiet ivory number buttons", (.60, .55, .39), .53)
    run = m.material("Muted teal start key", (.095, .28, .20), .54)
    lamp = m.material("Unlit amber lens", (.31, .21, .064), .42)
    tag = decal(m, "engine")
    slot_text = decal(m, "ticket")
    lcd = decal(m, "lcd")
    for x in (-.275, .275):
        for z in (-.223, .223):
            round_corners(m, under, (x, .031, z), (.091, .062, .096), .012)
    round_corners(m, slate, (0, .108, 0), (.690, .100, .616), .027)
    round_corners(m, skin, (0, .486, .007), (.713, .699, .625), .023)
    for y in (.303, .477, .652):
        round_corners(m, dark, (0, y, -.314), (.618, .151, .026), .008)
        round_corners(m, skin, (0, y, -.327), (.606, .137, .017), .007)
        m.box(dark, (0, y+.020, -.338), (.173, .044, .013))
        m.box(under, (0, y+.014, -.348), (.148, .016, .018))
    front_card(m, tag, .210, .751, -.309, .218, .036)
    for side in (-1, 1):
        m.box(under, (side*.357, .444, .085), (.012, .166, .220))
        for index in range(7):
            m.box(skin, (side*.366, .374+.021*index, .085), (.014, .010, .207))
    # Open catch well between the paper engine and scanner body.
    m.box(under, (0, .844, -.021), (.550, .027, .449))
    m.box(dark, (0, .906, .192), (.610, .147, .084))
    for side in (-1, 1):
        m.box(skin, (side*.321, .901, .006), (.093, .149, .574))
    m.box(slate, (0, .862, -.243), (.549, .023, .042))
    for x in (-.151, 0, .151):
        m.box(dark, (x, .859, -.049), (.012, .009, .327))
    round_corners(m, skin, (0, 1.022, .014), (.752, .145, .664), .032)
    round_corners(m, glass, (-.028, 1.105, .044), (.589, .025, .506), .016)
    round_corners(m, rim, (-.029, 1.149, .066), (.564, .079, .453), .024)
    m.box(dark, (-.026, 1.154, -.168), (.202, .021, .029))
    round_corners(m, slate, (-.023, 1.191, .103), (.418, .035, .265), .023)
    # The indicated scan advances on this visible window above the closed lid.
    sx, sy, sz = SCAN_TRACK
    round_corners(m, dark, (sx, sy-.0155, sz), (.273, .027, .051), .008)
    round_corners(m, glass, (sx, sy-.0025, sz), (.256, .005, .038), .005)
    round_corners(m, skin, (-.026, 1.232, .154), (.395, .064, .224), .023)
    m.box(under, (-.023, 1.251, .169), (.284, .022, .159))
    for x in (-.133, .089):
        m.box(slate, (x, 1.261, .163), (.021, .020, .137))
    m.box(slate, (-.023, 1.271, .238), (.274, .026, .039))

    round_corners(m, skin, (0, 1.137, -.255), (.654, .102, .166), .022)
    round_corners(m, slate, (0, 1.186, -.267), (.633, .016, .127), .019)
    round_corners(m, dark, (-.169, 1.194, -.267), (.207, .010, .085), .009)
    sheet(m, lcd, 1.200, -.169, -.267, .187, .060)
    front_card(m, slot_text, .096, 1.133, -.339, .300, .037)
    for row in range(2):
        for col in range(5):
            bx = -.019 + col*.032
            bz = -.290 + row*.030
            m.box(buttons if col < 4 else dark, (bx, 1.197, bz), (.022, .010, .018))
    round_corners(m, run, (.192, 1.200, -.267), (.055, .018, .043), .009)
    lx, ly, lz = COPIER_LAMP
    round_corners(m, lamp, (lx, ly-.004, lz), (.021, .008, .020), .004)
    return m


def pickup(folder):
    m = Model("print190-pickup", folder)
    wood = mapped(m, "Warm maple veneer with visible edge grain", "maple", metallic=0)
    slate = mapped(m, "Blue-grey counter and bay dividers", "slate", metallic=0)
    dark = m.material("Kick toe and drawer rims", (.048, .060, .052), .72)
    chrome = m.material("Dull pull handles", (.28, .31, .30), .46, .55)
    sign = decal(m, "pickup")
    round_corners(m, dark, (0, .041, .013), (.746, .082, .537), .022)
    round_corners(m, wood, (0, .087, .005), (.814, .046, .630), .020)
    for x in (-.377, .377):
        m.box(wood, (x, .443, .012), (.064, .666, .597))
    m.box(wood, (0, .441, .280), (.716, .671, .059))
    m.box(slate, (0, .340, -.014), (.727, .034, .568))
    m.box(slate, (0, .225, .004), (.025, .223, .552))
    m.box(wood, (0, .554, -.007), (.714, .038, .603))
    m.box(dark, (0, .666, -.288), (.718, .190, .020))
    for x in (-.177, .177):
        round_corners(m, wood, (x, .667, -.303), (.344, .171, .016), .006)
        m.box(chrome, (x, .709, -.321), (.151, .017, .025))
    round_corners(m, slate, (0, OUTPUT_Y-.028, -.006), (.870, .056, .706), .023)
    round_corners(m, slate, (0, .852, .280), (.800, .058, .117), .014)
    for x in (-.368, .368):
        m.box(slate, (x, .847, -.012), (.042, .050, .557))
    front_card(m, sign, 0, .801, -.361, .349, .043)
    return m


def stock_bundle(model, paper, wrap, label, x, y, z, width, depth, height):
    round_corners(model, paper, (x, y+height/2, z), (width, height, depth), .007)
    model.box(wrap, (x, y+height*.5, z), (width*.72, height+.002, depth+.005))
    front_card(model, label, x, y+height*.50, z-depth/2-.0035, width*.67, height*.81)


def paper_rack(folder):
    m = Model("print190-paper-rack", folder)
    slate = mapped(m, "Blue-grey enamel on folded sheet steel", "slate", metallic=0)
    kraft = mapped(m, "Brown paperboard and kraft wraps", "kraft", metallic=0)
    paper = m.material("Unbleached edge grain of stacked paper", (.73, .68, .54), .81)
    boxed = m.material("Blue-grey tri-fold cardboard", (.14, .24, .27), .76)
    dark = m.material("Dark pedestal caps", (.047, .049, .044), .78)
    labels = {key: decal(m, f"stock-{key}") for key, _, _, _ in STOCK}
    for x in (-.391, .391):
        for z in (-.294, .294):
            round_corners(m, dark, (x, .026, z), (.084, .052, .079), .010)
            m.box(slate, (x, .850, z), (.045, 1.617, .041))
        m.box(slate, (x, 1.075, 0), (.035, .044, .578))
    for y in (.282, .660, 1.031, 1.389, 1.643):
        round_corners(m, slate, (0, y-.028, 0), (.834, .056, .646), .013)
        m.box(slate, (0, y+.027, .290), (.794, .062, .054))
    m.box(slate, (0, .844, .294), (.040, 1.584, .040))
    for x in (-.179, .179):
        round_corners(m, kraft, (x, .396, .054), (.315, .228, .479), .012)
        round_corners(m, kraft, (x, .510, .054), (.325, .029, .490), .013)
        m.box(dark, (x, .458, -.192), (.103, .028, .009))
        m.box(boxed, (x, .360, -.189), (.155, .071, .008))
        front_card(m, labels["ledger"], x, .360, -.195, .144, .065)
    for index, (key, _, _, (w, d)) in enumerate(STOCK):
        x = (index-1)*.258
        # Two ranks keep a hand's width clear above the tallest pack.
        for row in range(2 if key != "ledger" else 1):
            stock_bundle(m, paper, kraft, labels[key], x, .661 + row*.076 - row*.001,
                         .024, w, d, .074)
        stock_bundle(m, paper, boxed, labels[key], x, 1.032, .025, w, d, .101)
    for x in (-.210, .173):
        for y in (1.390, 1.427, 1.464):
            round_corners(m, kraft, (x, y+.018, .033), (.303, .036, .428), .008)
            m.box(paper, (x-.009, y+.017, -.182), (.243, .027, .008))
    return m


def plaque(folder):
    m = Model("print190-plaque", folder)
    shell = mapped(m, "Painted steel sign shell", "slate", metallic=0)
    screw = m.material("Four weathered slot fasteners", (.33, .33, .28), .50, .60)
    sign = decal(m, "sign")
    round_corners(m, shell, (0, .112, -.018), (.794, .224, .036), .007)
    front_card(m, sign, 0, .112, -.037, .772, .207)
    for x in (-.372, .372):
        for y in (.022, .202):
            m.box(screw, (x, y, -.039), (.011, .009, .004))
    return m


def reading_guide(folder):
    m = Model("print190-reading-guide", folder)
    paper = m.material("Ivory paper leaves", (.72, .67, .51), .84)
    binding = m.material("Darker bound edge", (.12, .23, .09), .80)
    cover = decal(m, "guide")
    for x, z, y in ((-.005, .004, .003), (.002, .001, .008), (0, 0, .013)):
        round_corners(m, paper, (x, y, z), (.147, .006, .210), .004)
        m.box(binding, (x+.069, y+.001, z), (.008, .004, .204))
    sheet(m, cover, .0165, 0, 0, .146, .208)
    return m


def verify_support(path, center, size, clearance):
    blob = path.read_bytes()
    length = unpack_from("<I", blob, 12)[0]
    doc = json.loads(blob[20:20+length])
    payload = blob[28+length:]
    points = []
    for primitive in doc["meshes"][0]["primitives"]:
        xy = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
        ids = [index for (index,) in stream(doc, payload, primitive["indices"], "<H")]
        points.extend([xy[i] for i in ids[j:j+3]] for j in range(0, len(ids), 3))

    x, y, z = center
    half_w, half_d = (axis / 2 for axis in size)
    epsilon = .00002

    def support_clip(triangle, inset):
        section = clip(triangle, 0, x-half_w+inset, x+half_w-inset)
        return clip(section, 2, z-half_d+inset, z+half_d-inset)

    actual = sum(horizontal_area(support_clip(face, 0.)) for face in points
                 if all(abs(pos[1] - y) < epsilon for pos in face))
    assert abs(actual - size[0]*size[1]) < epsilon, (path, center, actual)
    for face in points:
        interior = support_clip(face, epsilon)
        assert not clip(interior, 1, y+epsilon, y+clearance), (path, center, face)
    return {"center_m": center, "width_depth_m": size, "clearance_m": clearance}


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="print190-") as temp:
        folder = Path(temp)
        graphics(folder)
        materials(folder)
        audit = {}
        for build in (copy_desk, copier, pickup, paper_rack, plaque, reading_guide):
            model = build(folder)
            model.write(args.output)
            path = args.output / f"{model.name}.glb"
            stats = inspect(path, (.45, 1.76, .41))
            if build is pickup:
                stats["output_support"] = verify_support(path, (0, OUTPUT_Y, OUTPUT_Z), OUTPUT_SIZE, .140)
            if build is copier:
                stats["lamp_surface"] = verify_support(path, COPIER_LAMP, (.012, .012), .007)
                stats["scan_track"] = verify_support(path, SCAN_TRACK, (.244, .026), .008)
            audit[path.name] = stats
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
