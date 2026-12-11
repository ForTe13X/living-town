"""Build the Prairie Transfer interchange departure board.

The one-cell pedestal stands centered on Y=0 and faces the walkway along
local -Z. Live glyphs belong at X=-.207 for local bus and +.207 for subway,
Y=1.592 and Z=-.216. No route, station name or departure time is baked in.
"""

from argparse import ArgumentParser
import json
from math import cos, sin
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_airport179 import brand
from build_court_props import Model, ROOT
from build_grocer164_fixtures import round_corners
from build_grocer166_van import box_clip
from build_retail154_sales import stream
from build_transit172 import front_quad
from build_transit177 import aggregate, inspect
from build_woodworks import axle, profile_box
from build_workshop157_bench import enamel, finish, mapped


INK = (26, 47, 49)
CREAM = (242, 232, 209)
OCHRE = (232, 181, 100)
BUS = (34, 108, 92)
RAIL = (59, 84, 128)
BOARD_SLOTS = (-.207, .207)
BOARD_Y = 1.592
DISPLAY_Z = -.216
LENS_WIDTH = .315
LENS_HEIGHT = .188


def letter(draw, text, center, size, width, ink):
    while True:
        font = ImageFont.load_default(size=size)
        if font.getlength(text) <= width:
            break
        size -= 1
    draw.text(center, text, font=font, fill=ink, anchor="mm")


def vehicle_icon(draw, center, accent, *, rail):
    x, y = center
    draw.rounded_rectangle((x-49, y-55, x+49, y+55), 14, fill=accent)
    draw.rounded_rectangle((x-27, y-34, x+27, y+25), 8, fill=CREAM)
    draw.rounded_rectangle((x-20, y-26, x+20, y-5), 3, fill=accent)
    draw.ellipse((x-19, y+5, x-10, y+14), fill=accent)
    draw.ellipse((x+10, y+5, x+19, y+14), fill=accent)
    if rail:
        draw.line((x-13, y+27, x-22, y+38), fill=CREAM, width=5)
        draw.line((x+13, y+27, x+22, y+38), fill=CREAM, width=5)
        draw.line((x-18, y+34, x+18, y+34), fill=CREAM, width=4)
    else:
        for side in (-1, 1):
            wheel = x+side*18
            draw.rounded_rectangle((wheel-5, y+22, wheel+5, y+34), 3, fill=CREAM)


def graphics(folder):
    masthead = Image.new("RGB", (1024, 256), INK)
    draw = ImageDraw.Draw(masthead)
    brand(draw, (87, 96))
    letter(draw, "PRAIRIE TRANSFER", (569, 90), 108, 810, CREAM)
    draw.line((31, 161, 992, 161), fill=OCHRE, width=5)
    letter(draw, "NEXT DEPARTURES", (512, 207), 57, 944, OCHRE)
    masthead.save(folder / "interchange-masthead.png")

    for name, paint, rail in [("LOCAL BUS", BUS, False), ("SUBWAY", RAIL, True)]:
        label = Image.new("RGB", (512, 128), paint)
        draw = ImageDraw.Draw(label)
        vehicle_icon(draw, (66, 61), INK, rail=rail)
        letter(draw, name, (315, 62), 71, 346, CREAM)
        draw.line((0, 124, 511, 124), fill=OCHRE, width=4)
        label.save(folder / ("interchange-rail.png" if rail else "interchange-bus.png"))

    guide = Image.new("RGB", (1024, 512), CREAM)
    draw = ImageDraw.Draw(guide)
    draw.rectangle((0, 0, 1023, 86), fill=INK)
    letter(draw, "SECONDS TO BOARD", (512, 45), 61, 940, CREAM)
    for x, accent, rail, destination in [(235, RAIL, True, "PLATFORM"),
                                         (789, BUS, False, "STREET STOP")]:
        vehicle_icon(draw, (x, 198), accent, rail=rail)
        draw.line((x, 261, x, 303, 512, 303), fill=accent, width=13, joint="curve")
        letter(draw, destination, (x, 395), 57, 389, accent)
    draw.ellipse((487, 278, 537, 328), fill=INK, outline=OCHRE, width=7)
    draw.line((34, 455, 989, 455), fill=(177, 157, 121), width=4)
    letter(draw, "FOLLOW THE MARKED WALK", (512, 482), 35, 940, INK)
    guide.save(folder / "interchange-connection.png")
    draw.rectangle((0, 0, 1023, 86), fill=INK)
    letter(draw, "TRANSFER GUIDE", (512, 45), 67, 940, CREAM)
    guide.save(folder / "interchange-rear-guide.png")


def brushed(x, y):
    return .51*sin(1.72*y + .017*x) + .23*cos(.64*y - .071*x)


def materials(folder):
    graphics(folder)
    finish(folder, "interchange-coat", (37, 76, 72), enamel, .08, 131, 19, 183201)
    finish(folder, "interchange-metal", (159, 166, 160), brushed, .07, 143, 196, 183202)
    finish(folder, "interchange-granite", (172, 170, 152), aggregate, .14, 193, 0, 183203)


def information(folder):
    model = Model("transit183-information", folder)
    coat = mapped(model, "Prairie green satin powder coat", "interchange-coat", metallic=1.)
    metal = mapped(model, "Brushed aluminium trim", "interchange-metal", metallic=1.)
    stone = mapped(model, "Honed slip-resistant aggregate base", "interchange-granite", metallic=0.)
    trim = model.material("Patinated yellow brass reveals", (.40, .28, .153), .50, .66)
    dark = model.material("Recessed charcoal cabinet frame", (.034, .051, .049), .55, .16)
    lens = model.material("Low-reflection smoked digit lens", (.014, .021, .020), .44)

    round_corners(model, stone, (0., .043, .018), (.922, .086, .484), .049)
    round_corners(model, metal, (0., .102, .020), (.750, .036, .354), .034)
    round_corners(model, coat, (0., .543, .054), (.311, .873, .198), .031)
    round_corners(model, metal, (0., .652, .052), (.382, .052, .218), .023)
    for x in (-.088, .088):
        model.box(dark, (x, .338, -.047), (.022, .386, .012))
    for x in (-.299, .299):
        for z in (-.104, .121):
            axle(model, metal, (x, .125, z), 1, .013, .024, 6)

    # Side cheeks taper into the support; their open front frames the panels.
    round_corners(model, coat, (0., 1.452, -.027), (.880, 1.303, .233), .029)
    for side in (-1, 1):
        x = side * .421
        profile_box(model, coat, (x-.025, x+.025), [(.781, -.101), (1.041, .090),
                    (2.098, .103), (2.127, -.150), (1.825, -.186), (1.018, -.186)])
        for y in (.901, 1.416, 1.862, 2.062):
            axle(model, metal, (side*.391, y, -.183), 2, .013, .011, 8)
    round_corners(model, metal, (0., 2.110, -.051), (.903, .023, .293), .021)
    round_corners(model, coat, (0., 2.139, -.052), (.930, .039, .333), .025)

    def print_face(name, texture, z, left, right, bottom, top, *, rear=False):
        surface = model.material(name, (1., 1., 1.), .60, base=texture)
        front_quad(model, surface, z, left, right, bottom, top, rear=rear)

    print_face("Prairie Transfer masthead", "interchange-masthead.png", -.180,
               -.382, .382, 1.854, 2.082)
    print_face("Vitrefied transfer guide", "interchange-connection.png", -.181,
               -.368, .368, .908, 1.433)
    print_face("Rear pedestrian transfer guide", "interchange-rear-guide.png", .096,
               -.350, .350, .997, 1.522, rear=True)
    for y, frame in [(.826, metal), (.869, trim)]:
        model.box(frame, (0., y, -.098), (.795, .016, .177))

    model.box(dark, (0., 1.635, -.164), (.810, .381, .037))
    for x, service in zip(BOARD_SLOTS, ("bus", "rail"), strict=True):
        print_face(f"{service.title()} service legend", f"interchange-{service}.png", -.207,
                   x-.166, x+.166, 1.710, 1.815)
        model.box(trim, (x, BOARD_Y, -.190), (.343, .218, .027))
        front_quad(model, lens, -.205, x-LENS_WIDTH/2, x+LENS_WIDTH/2,
                   BOARD_Y-LENS_HEIGHT/2, BOARD_Y+LENS_HEIGHT/2)

    # Raked rear louvers shelter the display electronics from rain.
    for x in (-.147, .147):
        model.box(dark, (x, 1.725, .096), (.204, .112, .016))
        for y in (1.693, 1.716, 1.739, 1.762):
            profile_box(model, coat, (x-.094, x+.094),
                        [(y-.004, .096), (y+.005, .098), (y+.010, .119), (y+.001, .120)])
    return model


def attach_metadata(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Transfer interchange"
    doc["asset"]["extras"] = {"metersPerUnit": 1, "publicFacing": "-Z"}


def verify(path):
    audit = inspect(path, (.465, 2.16, .26))
    raw = path.read_bytes()
    size = unpack_from("<I", raw, 12)[0]
    doc, payload = json.loads(raw[20:20+size]), raw[28+size:]
    triangles = []
    for primitive in doc["meshes"][0]["primitives"]:
        vertices = stream(doc, payload, primitive["attributes"]["POSITION"], "<3f")
        indices = [index for (index,) in stream(doc, payload, primitive["indices"], "<H")]
        triangles.extend(tuple(vertices[i] for i in indices[k:k+3])
                         for k in range(0, len(indices), 3))
    for x in BOARD_SLOTS:
        clear = ((0, x-.1515, x+.1515), (1, BOARD_Y-.092, BOARD_Y+.092),
                 (2, -.26, DISPLAY_Z+.001))
        assert not any(box_clip(triangle, clear) for triangle in triangles), ("Blocked digit slot", x)
    audit["digit_slots_m"] = [[x, BOARD_Y, DISPLAY_Z] for x in BOARD_SLOTS]
    audit["clear_digit_windows_m"] = [.303, .184]
    return audit


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="transit183-") as inputs:
        folder = Path(inputs)
        materials(folder)
        board = information(folder)
        board.write(args.output, configure_scene=attach_metadata)
        path = args.output / f"{board.name}.glb"
        audit = {path.name: verify(path)}
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
