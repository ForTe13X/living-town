"""Author the Prairie Loop street entrance and underground station kit.

Coordinates are in metres. The headhouse origin is the street threshold, with
its open approach facing -Z and the covered passage continuing to +Z. Free
standing fixtures use their plan centre as the floor origin and face -Z. Wall
signs and the tile liner use the wall face as Z=0, projecting into -Z. The
track and tactile edge repeat in one-metre sections along local Z.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import hypot
from pathlib import Path
from random import Random
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_grocer166_van import box_clip
from build_retail154_sales import stream
from build_transit172 import front_quad, glass, side_quad
from build_woodworks import axle, profile_box


CREAM = (241, 236, 218)
TEAL = (25, 80, 72)
INK = (18, 39, 39)
AMBER = (220, 157, 66)
WHITE = (253, 249, 237)


def label(draw, value, center, size, fill=CREAM, anchor="mm"):
    draw.text(center, value, font=ImageFont.load_default(size=size), fill=fill, anchor=anchor,
              stroke_width=int(size >= 52), stroke_fill=fill)


def route_mark(draw, x, y, size, color, background):
    draw.rounded_rectangle((x, y, x+size, y+size), radius=size*.15, fill=color)
    for i in (0, 1, 2):
        inset = size*(.16+i*.095)
        draw.arc((x+inset, y+inset*.70, x+size-inset, y+size-inset*.70),
                 204, 311, fill=background, width=max(1, round(size*.06)))


def signs(folder):
    sign = Image.new("RGB", (768, 162), TEAL)
    draw = ImageDraw.Draw(sign)
    draw.rounded_rectangle((3, 3, 764, 158), radius=13, outline=CREAM, width=4)
    route_mark(draw, 33, 29, 100, CREAM, TEAL)
    draw.line((158, 34, 158, 125), fill=AMBER, width=7)
    label(draw, "PRAIRIE LOOP", (435, 60), 60)
    label(draw, "SUBWAY ENTRANCE", (435, 118), 35)
    draw.line((664, 72, 664, 115), fill=CREAM, width=8)
    draw.line([(645, 99), (664, 118), (683, 99)], fill=CREAM, width=8)
    sign.save(folder / "entry.png")

    sign = Image.new("RGB", (248, 768), TEAL)
    draw = ImageDraw.Draw(sign)
    draw.rounded_rectangle((2, 2, 245, 765), radius=12, outline=CREAM, width=5)
    route_mark(draw, 48, 44, 152, CREAM, TEAL)
    label(draw, "SUBWAY", (124, 259), 48)
    label(draw, "PRAIRIE LOOP", (124, 325), 29)
    draw.rectangle((35, 406, 213, 415), fill=AMBER)
    draw.line((124, 478, 124, 596), fill=CREAM, width=13)
    draw.line([(80, 562), (124, 608), (168, 562)], fill=CREAM, width=13)
    label(draw, "ENTRANCE", (124, 685), 30)
    sign.save(folder / "marker.png")

    sign = Image.new("RGB", (462, 520), INK)
    draw = ImageDraw.Draw(sign)
    draw.rectangle((8, 8, 453, 509), outline=(92, 145, 132), width=4)
    route_mark(draw, 31, 30, 55, CREAM, TEAL)
    label(draw, "PRAIRIE LOOP", (107, 56), 36, anchor="lm")
    draw.rectangle((29, 111, 432, 168), fill=(52, 116, 101))
    label(draw, "FARE INFORMATION", (231, 138), 31)
    for i, word in enumerate(("Single ride", "Day pass", "Bus transfer")):
        top = 199 + i*77
        draw.rounded_rectangle((31, top, 428, top+56), radius=8, fill=(232, 231, 213))
        label(draw, word, (48, top+28), 28, INK, "lm")
        draw.line([(390, top+17), (401, top+28), (390, top+39)], fill=TEAL, width=4)
    draw.line((31, 457, 428, 457), fill=(95, 148, 139), width=2)
    label(draw, "STATION SERVICE", (230, 485), 26)
    sign.save(folder / "ticket.png")

    for name, heading, subheading, arrow in (
        ("concourse-sign", "TRAINS", "PLATFORM  /  LIFT", "down"),
        ("platform-sign", "PLATFORM", "EXIT  /  PRAIRIE LOOP BUSES", "up"),
    ):
        sign = Image.new("RGB", (768, 228), INK)
        draw = ImageDraw.Draw(sign)
        draw.rectangle((14, 12, 753, 215), outline=(63, 110, 101), width=5)
        route_mark(draw, 44, 57, 111, CREAM, TEAL)
        draw.line((185, 42, 185, 186), width=7, fill=AMBER)
        label(draw, heading, (225, 80), 61, anchor="lm")
        label(draw, subheading, (229, 160), 32, anchor="lm")
        draw.line((684, 68, 684, 147), fill=CREAM, width=9)
        tip = 152 if arrow == "down" else 63
        shoulder = tip + (-26 if arrow == "down" else 26)
        draw.line([(660, shoulder), (684, tip), (708, shoulder)], fill=CREAM, width=9)
        sign.save(folder / (name + ".png"))


def tile_textures(folder):
    width, height = 320, 720
    albedo = Image.new("RGB", (width, height))
    level = Image.new("L", (width, height))
    rgb, relief = albedo.load(), level.load()
    grain = Random(420173)
    tint = [[grain.randrange(-11, 12) for _ in range(5)] for _ in range(12)]
    for y in range(height):
        row, ty = divmod(y, 60)
        for x in range(width):
            col, tx = divmod((x+(40 if row % 2 else 0)) % width, 80)
            edge = min(ty, 59-ty, tx, 79-tx)
            if edge <= 1:
                base = (156, 147, 126) if row < 8 else (112, 113, 106)
                value = 42 + edge*12
            else:
                base = (223, 220, 200)
                if row == 7:
                    base = (183, 125, 63)
                elif row in (8, 9):
                    base = (38, 104, 93) if (row+col) % 4 else (48, 121, 108)
                elif row > 9:
                    base = (116, 123, 116)
                value = min(224, 63+(edge-1)*42)
            drift = tint[row][col] + grain.randrange(-3, 4)
            rgb[x, y] = tuple(max(0, min(255, c+drift)) for c in base)
            relief[x, y] = value
    normal = Image.new("RGB", albedo.size)
    normals = normal.load()
    for y in range(height):
        for x in range(width):
            dx = (relief[(x-1) % width, y] - relief[(x+1) % width, y])/260
            dy = (relief[x, (y+1) % height] - relief[x, (y-1) % height])/260
            length = hypot(dx, dy, 1.)
            normals[x, y] = tuple(round(127.5*(v/length+1)) for v in (dx, dy, 1.))
    albedo.save(folder / "subway-tile.png")
    normal.save(folder / "subway-normal.png")


def wood_texture(folder):
    color = Image.new("RGB", (256, 64))
    draw = ImageDraw.Draw(color)
    grain = Random(970173)
    for y in range(64):
        tone = grain.randrange(-13, 16)
        draw.line((0, y, 255, y), fill=(144+tone, 101+tone, 62+tone))
        for _ in range(4):
            x = grain.randrange(256)
            mid = grain.randrange(-14, 4)
            draw.line((x, y, min(x+grain.randrange(2, 82), 255), y),
                      fill=(148+tone+mid, 105+tone+mid, 66+tone+mid))
    color.save(folder / "subway-oak.png")


def materials(m):
    return {
        "teal": m.material("Baked Prairie teal enamel", (.052, .257, .220), .43, .38),
        "light": m.material("Ivory powder-coated fascia", (.67, .663, .567), .42, .43),
        "steel": m.material("Satin stainless steel", (.45, .48, .465), .34, .73),
        "dark": m.material("Dark polymer and graphite castings", (.039, .051, .048), .78, .12),
        "stone": m.material("Warm cast concrete", (.444, .429, .383), .89),
        "amber": m.material("Amber line enamel", (.76, .389, .073), .46, .17),
    }


def plane_front(m, material, z, center, size, *, rear=False):
    x, y = center
    w, h = size
    front_quad(m, material, z, x-w/2, x+w/2, y-h/2, y+h/2, rear=rear)


def headhouse(folder):
    m = Model("transit173-headhouse", folder)
    mat = materials(m)
    panel = glass(m, "Laminated blue-green glazing", (.18, .35, .32), .31)
    skylight = glass(m, "Frosted skylight", (.37, .55, .48), .53)
    sign = m.material("Prairie Loop street entrance sign", (1, 1, 1), .47, base="entry.png")
    lamp = m.material("Warm canopy light diffuser", (.82, .73, .51), .63)
    m.materials[lamp]["emissiveFactor"] = [.54, .42, .24]
    for side in (-1, 1):
        # The outer 0.203 m houses the columns, glazing and curb. The front
        # aperture has at least 2.60 m clear for the public stair.
        m.box(mat["stone"], (side*1.399, .147, 2.100), (.198, .294, 3.750))
        m.box(mat["light"], (side*1.400, .308, 2.102), (.196, .035, 3.725))
        for z in (.213, 2.010, 3.795):
            height = 2.677 - z*.085
            m.box(mat["dark"], (side*1.383, .038, z), (.149, .076, .194))
            m.box(mat["teal"], (side*1.383, height/2, z), (.113, height, .125))
            m.box(mat["steel"], (side*1.383, .393, z), (.123, .061, .144))
            m.box(mat["steel"], (side*1.383, height-.078, z), (.135, .072, .181))
            for dz in (-.062, .062):
                axle(m, mat["steel"], (side*1.389, .081, z+dz), 1, .010, .009, 8)
        for z0, z1 in ((.284, 1.947), (2.075, 3.732)):
            side_quad(m, panel, side, z0, z1, .451, .451,
                      2.545-z0*.085, 2.545-z1*.085, 1.390, 1.390)
            for y in (1.195, 1.247):
                side_quad(m, mat["light"], side, z0, z1, y, y, y+.022, y+.022, 1.386, 1.386)
            m.box(mat["teal"], (side*1.392, .426, (z1+z0)/2), (.048, .063, z1-z0))
        # Continuous steel handrail behind the protective edge.
        rod(m, mat["steel"], (side*1.344, .890, .271), (side*1.344, .890, 3.762), .020, .020, 10)
        for z in (.300, 1.480, 2.580, 3.704):
            rod(m, mat["steel"], (side*1.352, .892, z), (side*1.391, .826, z), .014, .013, 8)
    # Inclined folded canopy, clear down the middle to admit daylight.
    roof = [(2.746, .000), (2.437, 4.000), (2.572, 4.000), (2.912, .000)]
    for xspan in ((-1.500, -.405), (.405, 1.500)):
        profile_box(m, mat["light"], xspan, roof)
    profile_box(m, skylight, (-.399, .399),
                [(2.809, .072), (2.489, 3.935), (2.535, 3.935), (2.858, .072)])
    for x in (-1.475, -.409, .409, 1.475):
        profile_box(m, mat["teal"], (x-.018, x+.018),
                    [(2.719,.009), (2.420,3.993), (2.570,3.993), (2.912,.009)])
    for z in (.278, 1.196, 2.116, 3.062, 3.889):
        y = 2.815-z*.079
        m.box(mat["steel"], (0, y, z), (.849, .039, .062))
        for x in (-.957, .960):
            m.box(mat["light"], (x, y-.083, z), (.984, .042, .037))
    # Locate the fascia below the roof and leave a real separation between the
    # powder-coated backing and the wayfinding face.
    m.box(mat["teal"], (0, 2.576, .119), (2.994, .334, .204))
    m.box(mat["light"], (0, 2.575, .018), (2.783, .312, .022))
    plane_front(m, sign, .002, (0, 2.575), (2.737, .286))
    m.box(mat["teal"], (0, 2.469, 3.913), (2.985, .096, .158))
    for x in (-.692, .692):
        m.box(mat["dark"], (x, 2.684, .474), (.456, .036, .091))
        m.box(lamp, (x, 2.664, .474), (.403, .013, .062))
    return m


def marker(folder):
    m = Model("transit173-marker", folder)
    mat = materials(m)
    sign = m.material("Prairie Loop subway wayfinding", (1, 1, 1), .42, base="marker.png")
    m.box(mat["stone"], (0, .035, 0), (.358, .070, .328))
    m.box(mat["steel"], (0, .080, 0), (.297, .020, .277))
    round_corners(m, mat["teal"], (0, .784, 0), (.187, 1.398, .173), .034)
    round_corners(m, mat["teal"], (0, 1.914, 0), (.476, 1.436, .162), .036)
    for side in (-1, 1):
        plane_front(m, sign, side*.082, (0, 1.915), (.407, 1.367), rear=side>0)
    m.box(mat["amber"], (0, 1.244, 0), (.447, .013, .169))
    return m


def ticket_bank(folder):
    m = Model("transit173-ticket-bank", folder)
    mat = materials(m)
    screen = m.material("Fare information display", (1, 1, 1), .31, .12, base="ticket.png")
    m.materials[screen]["emissiveTexture"] = m.materials[screen]["pbrMetallicRoughness"]["baseColorTexture"]
    m.materials[screen]["emissiveFactor"] = [.29, .29, .23]
    m.box(mat["stone"], (0, .045, .009), (.88, .090, .462))
    round_corners(m, mat["teal"], (0, .933, .025), (.856, 1.700, .413), .045)
    m.box(mat["steel"], (0, .138, -.174), (.811, .145, .083))
    m.box(mat["dark"], (0, 1.244, -.192), (.746, .831, .027))
    plane_front(m, screen, -.209, (-.095, 1.249), (.515, .649))
    m.box(mat["amber"], (0, 1.702, -.178), (.747, .025, .044))
    m.box(mat["steel"], (.245, 1.342, -.216), (.109, .099, .029))
    m.box(mat["dark"], (.245, 1.339, -.232), (.069, .016, .010))
    for y in (.945, 1.078):
        m.box(mat["dark"], (.245, y, -.213), (.111, .062, .038))
        m.box(mat["amber"], (.247, y+.014, -.233), (.050, .009, .008))
    m.box(mat["dark"], (-.006, .624, -.191), (.318, .126, .042))
    m.box(mat["steel"], (-.006, .564, -.221), (.321, .030, .026))
    m.box(mat["steel"], (0, 1.826, .024), (.868, .102, .423))
    for x in (-.293, .293):
        m.box(mat["dark"], (x, 1.885, .017), (.081, .029, .181))
    return m


def validator(folder):
    m = Model("transit173-validator", folder)
    mat = materials(m)
    green = m.material("Entry reader indicator", (.19, .66, .25), .33)
    m.materials[green]["emissiveFactor"] = [.12, .40, .095]
    m.box(mat["steel"], (0, .042, 0), (.296, .084, .392))
    round_corners(m, mat["teal"], (0, .531, .012), (.248, .933, .348), .037)
    round_corners(m, mat["dark"], (0, 1.006, -.009), (.292, .231, .370), .047)
    for x in (-.101, .101):
        m.box(mat["steel"], (x, 1.117, -.010), (.017, .020, .266))
    m.box(mat["amber"], (0, 1.126, -.088), (.140, .012, .119))
    m.box(green, (0, 1.127, .051), (.097, .014, .049))
    m.box(mat["steel"], (0, .897, -.180), (.104, .121, .024))
    m.box(mat["dark"], (0, .901, -.194), (.067, .015, .011))
    return m


def bench(folder):
    m = Model("transit173-bench", folder)
    mat = materials(m)
    oak = m.material("Oiled ribbed oak slats", (1, 1, 1), .72, base="subway-oak.png")
    for x in (-.750, .750):
        m.box(mat["dark"], (x, .025, .035), (.189, .050, .432))
        m.box(mat["teal"], (x, .208, .087), (.094, .312, .114))
        m.box(mat["teal"], (x, .435, .025), (.078, .080, .506))
        rod(m, mat["teal"], (x,.431,.176), (x,.948,.245), .040, .034, 10)
        rod(m, mat["steel"], (x,.515,-.181), (x,.659,-.181), .023, .020, 10)
        rod(m, mat["steel"], (x,.659,-.181), (x,.659,.205), .021, .019, 10)
        for z in (-.152, .207):
            axle(m, mat["steel"], (x,.055,z), 1, .013, .018, 8)
    for i, z in enumerate((-.197, -.103, -.009, .085, .179)):
        uv = (0., .10+(i%3)*.15, 1., .22+(i%3)*.15)
        m.box(oak, (0, .470, z), (1.882, .056, .077), uv)
    for y, z in ((.699,.204), (.806,.217), (.914,.231)):
        m.box(oak, (0, y, z), (1.882, .081, .056))
        for x in (-.759, .759):
            axle(m, mat["steel"], (x, y, z-.029), 2, .007, .009, 8)
    m.box(mat["teal"], (0, .412, .170), (1.64, .060, .084))
    return m


def wall_sign(folder, name, width, center_y):
    m = Model("transit173-" + name, folder)
    mat = materials(m)
    screen = m.material("Prairie Loop porcelain directional sign", (1, 1, 1), .55,
                        base=name + ".png")
    height = width * (228/768)
    m.box(mat["steel"], (0, center_y, -.020), (width, height+.027, .040))
    m.box(mat["dark"], (0, center_y, -.041), (width-.017, height+.009, .016))
    plane_front(m, screen, -.050, (0, center_y), (width-.046, height-.016))
    for x in (-width/2+.009, width/2-.009):
        for y in (center_y-height/2+.023, center_y+height/2-.023):
            axle(m, mat["steel"], (x, y, -.052), 2, .005, .004, 8)
    return m


def concourse_sign(folder):
    return wall_sign(folder, "concourse-sign", 1.92, 1.900)


def platform_sign(folder):
    return wall_sign(folder, "platform-sign", 1.92, 1.870)


def tile_liner(folder):
    m = Model("transit173-tile-liner", folder)
    porcelain = m.material("Glazed ceramic with amber and teal trim", (1, 1, 1), .61,
                           .03, base="subway-tile.png", normal="subway-normal.png")
    plane_front(m, porcelain, -.017, (0, 1.200), (1.000, 2.400))
    return m


def tactile(folder):
    m = Model("transit173-tactile", folder)
    mat = materials(m)
    face = m.material("Matte amber warning plate", (.70, .397, .098), .86)
    dome = m.material("Textured safety studs", (.87, .556, .158), .71)
    m.box(mat["stone"], (0, .002, 0), (.44, .004, 1.000))
    for z in (-.25, .25):
        m.box(face, (0, .008, z), (.431, .012, .494))
    for x in (-.171, -.086, 0., .086, .171):
        for z in (-.448, -.348, -.248, -.148, -.048, .048, .148, .248, .348, .448):
            rod(m, dome, (x,.012,z), (x,.023,z), .0235, .0155, 10)
    return m


def track(folder):
    m = Model("transit173-track", folder)
    mat = materials(m)
    ballast = m.material("Coal-gray rail-bed aggregate", (.071, .079, .077), .98)
    dirt = m.material("Dark stone around fasteners", (.092, .089, .076), .95)
    gauge = 1.435
    head = .075
    center = (gauge+head)/2
    m.box(ballast, (0, .028, 0), (2.800, .056, 1.000))
    for x in (-1.255, 1.255):
        m.box(dirt, (x, .062, 0), (.256, .025, .986))
    for z in (-.250, .250):
        round_corners(m, mat["stone"], (0, .077, z), (2.39, .061, .223), .037)
        for x in (-center, center):
            m.box(mat["dark"], (x, .105, z), (.238, .024, .209))
            for sign in (-1, 1):
                clamp = x+sign*.085
                m.box(mat["steel"], (clamp, .132, z), (.062, .050, .101))
                axle(m, mat["dark"], (clamp+sign*.012, .165, z), 1, .019, .016, 8)
    for x in (-center, center):
        m.box(mat["dark"], (x, .129, 0), (.135, .029, 1.000))
        m.box(mat["steel"], (x, .159, 0), (.034, .067, 1.000))
        m.box(mat["steel"], (x, .197, 0), (head, .027, 1.000))
    return m


def configure(doc):
    doc["asset"]["generator"] = "Survival Lab Prairie Loop station kit"
    if not doc["images"]:
        for name in ("images", "textures", "samplers"):
            del doc[name]


# Store allowed x/y/z extents here as a build-time contract with the fitter.
BOUNDS = {
    "headhouse": ((-1.50, 0., 0.), (1.50, 2.92, 4.0)),
    "marker": ((-.24, 0., -.17), (.24, 2.64, .17)),
    "ticket-bank": ((-.44, 0., -.24), (.44, 1.91, .24)),
    "validator": ((-.16, 0., -.20), (.16, 1.15, .20)),
    "bench": ((-.95, 0., -.28), (.95, .99, .28)),
    "concourse-sign": ((-.97, 1.58, -.06), (.97, 2.21, 0.)),
    "platform-sign": ((-.97, 1.55, -.06), (.97, 2.18, 0.)),
    "tile-liner": ((-.50, 0., -.018), (.50, 2.40, 0.)),
    "tactile": ((-.22, 0., -.50), (.22, .025, .50)),
    "track": ((-1.40, 0., -.50), (1.40, .22, .50)),
}


def measure(path):
    raw = path.read_bytes()
    assert unpack_from("<4sII", raw) == (b"glTF", 2, len(raw))
    size, kind = unpack_from("<I4s", raw, 12)
    assert kind == b"JSON"
    data, content = json.loads(raw[20:20+size]), raw[28+size:]
    images = data.get("images", [])
    assert all("uri" not in image for image in images)
    points, tris = [], []
    for part in data["meshes"][0]["primitives"]:
        vertices = stream(data, content, part["attributes"]["POSITION"], "<3f")
        indices = [i for (i,) in stream(data, content, part["indices"], "<H")]
        points.extend(vertices)
        tris.extend([vertices[i] for i in indices[k:k+3]] for k in range(0, len(indices), 3))
    lo, hi = [min(a) for a in zip(*points)], [max(a) for a in zip(*points)]
    name = path.stem.removeprefix("transit173-")
    low, high = BOUNDS[name]
    assert all(a-.0001 <= b <= c+.0001 for a, b, c in zip(low, lo, high)), (name, lo, hi)
    assert all(a-.0001 <= b <= c+.0001 for a, b, c in zip(low, hi, high)), (name, lo, hi)
    if name == "headhouse":
        clear = ((0, -1.299, 1.299), (1, 0.013, 2.315), (2, .0, 4.0))
        assert not any(box_clip(triangle, clear) for triangle in tris), "Head house pass-through blocked"
        in_front_of_sign = ((0, -1.365, 1.365), (1, 2.436, 2.714), (2, -.001, .001))
        assert not any(box_clip(triangle, in_front_of_sign) for triangle in tris), "Fascia obscured"
    if name == "track":
        heads = {round(x, 4) for x, y, _ in points if y > .205}
        assert abs(min(x for x in heads if x>0)*2-1.435) < .0001, heads
    return {
        "min_m": [round(x, 5) for x in lo],
        "max_m": [round(x, 5) for x in hi],
        "triangles": len(tris),
        "embedded_images": len(images),
        "sha256": sha256(raw).hexdigest(),
    }


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    receipt = {}
    with TemporaryDirectory(prefix="transit173-") as temp:
        folder = Path(temp)
        signs(folder)
        tile_textures(folder)
        wood_texture(folder)
        for build in (headhouse, marker, ticket_bank, validator, bench,
                      concourse_sign, platform_sign, tile_liner, tactile, track):
            model = build(folder)
            model.write(args.output, configure_scene=configure)
            path = args.output / (model.name + ".glb")
            receipt[path.name] = measure(path)
    if args.audit:
        args.audit.parent.mkdir(exist_ok=True, parents=True)
        args.audit.write_text(json.dumps(receipt, indent=2)+"\n", encoding="utf-8")


if __name__ == "__main__":
    main()
