"""Original Prairie Post lobby and workroom furnishings, built at metre scale.

Floor modules have their lowest support at Y=0. Wall modules have a back
plane at Z=0 and start at Y=0 relative to the fitted mounting height.
The front of every model is local -Z. The bench is centered between two cells.
"""

from argparse import ArgumentParser
import json
from math import cos, sin, tau
from pathlib import Path
from random import Random
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_postal185 import BRONZE, CREAM, INK, label, prairie_mark, print_material, pull
from build_retail154_sales import front_card
from build_woodworks import axle, profile_box
from build_workshop157_bench import enamel, finish, grain, mapped


def woven(x, y):
    return .40 * sin(x * 1.65) + .24 * sin(y * 2.07 + .23 * cos(x * .65))


def materials(folder):
    for name, color, pattern, relief, rough, metal, seed in (
        ("oak", (167, 124, 76), grain, .22, 158, 0, 18600),
        ("green", (53, 101, 86), enamel, .13, 145, 28, 18601),
        ("moss", (112, 126, 91), woven, .25, 215, 0, 18602),
        ("walnut", (113, 75, 53), grain, .18, 148, 0, 18603),
        ("burgundy", (116, 60, 60), enamel, .13, 136, 28, 18604),
        ("oxblood", (146, 73, 63), woven, .25, 201, 0, 18605),
    ):
        finish(folder, name, color, pattern, relief, rough, metal, seed)


def hardware(model):
    brass = model.material("Warm brushed brass", (.57, .37, .17), .43, .49)
    dark = model.material("Recessed joints and cast foot grips", (.060, .062, .050), .76)
    return brass, dark


def millwork(model, deco):
    hardwood = "walnut" if deco else "oak"
    paint = "burgundy" if deco else "green"
    timber = mapped(model, f"Oiled {hardwood} millwork", hardwood, metallic=0.)
    coating = mapped(model, f"Satin {paint} casework", paint, metallic=1.)
    return timber, coating


def waiting_bench(folder, deco):
    model = Model(name("waiting-bench", deco), folder)
    wood, paint = millwork(model, deco)
    brass, dark = hardware(model)
    seat = mapped(model, "Woven bench cushions", "oxblood" if deco else "moss", metallic=0.)
    for x in (-.853, .0, .853):
        for z in (-.237, .210):
            round_corners(model, dark, (x, .017, z), (.116, .034, .113), .017)
            model.box(paint, (x, .219, z), (.058, .377, .058))
        model.box(paint, (x, .255, -.013), (.064, .057, .477))
    model.box(paint, (0., .202, .181), (1.765, .052, .062))
    round_corners(model, wood, (0., .405, -.020), (1.854, .061, .530), .020)
    for x in (-.433, .433):
        round_corners(model, seat, (x, .452, -.040), (.808, .041, .428), .019)
        model.box(dark, (x, .432, -.039), (.790, .012, .423))
    for x in (-.864, .864):
        profile_box(model, wood, (x - .062, x + .062),
                    [(.411, -.218), (.411, -.138), (.621, -.128), (.627, .223),
                     (.591, .229), (.533, -.151)])
        rod(model, paint, (x, .29, .210), (x, .941, .256), .029, .029, 10)
        axle(model, brass, (x, .595, -.155), 0, .014, .021, 10)
    back = (.586, .192), (.580, .242), (.936, .290), (.941, .240)
    if deco:
        profile_box(model, wood, (-.848, .848), list(back))
        for x in (-.421, .421):
            profile_box(model, seat, (x - .385, x + .385),
                        [(.653, .162), (.647, .200), (.880, .237), (.889, .198)])
        model.box(brass, (0., .917, .243), (1.590, .012, .014))
    else:
        for y, z in ((.658, .212), (.756, .224), (.852, .240)):
            profile_box(model, wood, (-.851, .851),
                        [(y - .037, z - .033), (y - .041, z + .015),
                         (y + .038, z + .024), (y + .042, z - .025)])
    return model


def paper(model, material, x, y, z, width, depth):
    model.quad(material, [(x - width/2, y, z + depth/2), (x + width/2, y, z + depth/2),
                          (x + width/2, y, z - depth/2), (x - width/2, y, z - depth/2)])


def writing_desk(folder, deco):
    model = Model(name("writing-desk", deco), folder)
    wood, paint = millwork(model, deco)
    brass, dark = hardware(model)
    card = print_material(model, "Preprinted mailing form", "mailing-form")
    letter = model.material("Natural kraft envelope", (.61, .40, .21), .89)
    fibre = model.material("Stacked warm letter paper", (.82, .76, .60), .93)
    for side in (-1, 1):
        x = side * .379
        model.box(dark, (x, .016, .016), (.110, .032, .474))
        model.box(paint, (x, .478, .041), (.074, .896, .425))
        model.box(wood, (x, .515, -.178), (.076, .802, .028))
        if deco:
            for offset in (-.019, 0., .019):
                model.box(brass, (x + offset, .525, -.195), (.007, .745, .009))
    model.box(paint, (0., .497, .238), (.712, .784, .038))
    model.box(wood, (0., .875, -.217), (.700, .118, .035))
    round_corners(model, wood, (0., .950, -.027), (.932, .055, .591), .022)
    model.box(brass, (0., .939, -.320), (.850, .012, .012))
    model.box(paint, (0., 1.123, .231), (.866, .289, .040))
    model.box(wood, (0., 1.085, .160), (.865, .026, .131))
    model.box(wood, (0., 1.226, .226), (.887, .025, .048))
    for x in (-.428, -.176, .088, .428):
        model.box(wood, (x, 1.126, .157), (.022, .157, .146))
    for x, y in ((-.301, 1.111), (-.047, 1.105), (.239, 1.124)):
        for i in range(3):
            model.box(fibre, (x - .002*i, y + .006*i, .160), (.205, .010, .105))
    model.box(fibre, (-.192, .984, -.138), (.232, .012, .201))
    paper(model, card, -.192, .991, -.138, .227, .196)
    model.box(letter, (.216, .981, -.174), (.196, .008, .109))
    model.box(fibre, (.221, .987, -.174), (.110, .003, .062))
    model.box(dark, (.295, .983, .047), (.123, .017, .074))
    model.box(brass, (.295, .996, .052), (.092, .014, .046))
    rod(model, paint, (.316, 1.005, .037), (.279, 1.018, -.222), .008, .006, 8)
    return model


def staff_cabinet(folder, deco):
    model = Model(name("staff-cabinet", deco), folder)
    wood, paint = millwork(model, deco)
    brass, dark = hardware(model)
    kraft = model.material("Folded archive carton", (.58, .40, .22), .83)
    blue = model.material("Linen-backed register covers", (.14, .23, .25), .86)
    ivory = model.material("Paper register edges and carton labels", (.79, .73, .61), .89)
    rust = model.material("Brick red dispatch folders", (.46, .21, .139), .70)
    for side in (-1, 1):
        model.box(dark, (side * .376, .037, 0.), (.104, .074, .401))
        model.box(wood, (side * .420, .857, .010), (.057, 1.568, .429))
    model.box(wood, (0., .860, .205), (.812, 1.584, .032))
    for y in (.110, .716, 1.035, 1.326, 1.655):
        round_corners(model, wood, (0., y, -.001), (.889, .043, .448), .012)
    for x in (-.206, .206):
        model.box(paint, (x, .415, -.213), (.394, .550, .037))
        model.box(wood, (x, .429, -.230), (.328, .432, .012))
        pull(model, brass, x - (.085 if x > 0 else -.085), .498, -.238, .066)
    for x in (-.283, .013, .273):
        y, z = .820, .010
        model.box(kraft, (x, y, z), (.235, .153, .262))
        model.box(kraft, (x, y + .081, z), (.248, .024, .276))
        model.box(ivory, (x, y, -.122), (.082, .045, .003))
        model.box(dark, (x, y + .056, -.124), (.064, .015, .006))
    for i, cover in enumerate((blue, blue, rust, blue, rust, rust)):
        x = -.347 + i*.092
        height = (.204, .220, .182, .217, .220, .189)[i]
        center = 1.057 + height/2
        model.box(cover, (x, center, .018), (.074, height, .255))
        model.box(ivory, (x, center, .013), (.065, height - .025, .222))
        model.box(ivory, (x, center + .022, -.111), (.045, .050, .004))
        axle(model, brass, (x, center - .045, -.114), 2, .011, .006, 8)
    for x, material in ((-.184, rust), (.231, blue)):
        model.box(dark, (x, 1.372, .021), (.326, .053, .282))
        for i in range(4):
            model.box(material, (x + .005*i, 1.401 + .015*i, .024), (.274, .012, .235))
    return model


def wall_frame(folder, role, deco):
    model = Model(name(role, deco), folder)
    hardwood = "walnut" if deco else "oak"
    wood = mapped(model, f"Oiled {hardwood} frames", hardwood, metallic=0.)
    dark = model.material("Fibreboard backing", (.080, .074, .058), .91)
    panel = print_material(model, "Printed civic notice" if role == "noticeboard" else
                           "Original regional artwork", name(role, deco))
    width, height = .920, (.478 if role == "noticeboard" else .560)
    model.box(dark, (0., height/2, -.014), (width, height, .028))
    for side in (-1, 1):
        model.box(wood, (side*(width/2 - .017), height/2, -.026), (.034, height, .031))
    for y in (.017, height - .017):
        model.box(wood, (0., y, -.026), (width - .066, .034, .031))
    front_card(model, panel, 0., height/2, -.031, width - .075, height - .075)
    if deco:
        brass = model.material("Warm brushed brass corner caps", (.57, .37, .17), .43, .49)
        for side in (-1, 1):
            for y in (.028, height - .028):
                model.box(brass, (side*(width/2 - .018), y, -.045), (.030, .052, .010))
    return model


def basin_shell(model, material, profile):
    """Sweep elliptical rings from exterior bottom across the rim into the bowl."""
    def ring(y, x_radius, z_radius, z_center):
        return [(x_radius*cos(i*tau/24), y, z_center + z_radius*sin(i*tau/24))
                for i in range(24)]

    prev = ring(*profile[0])
    for next_profile in profile[1:]:
        next_ring = ring(*next_profile)
        for i in range(24):
            j = (i + 1) % 24
            model.quad(material, [prev[i], next_ring[i], next_ring[j], prev[j]])
        prev = next_ring


def restroom_toilet(folder):
    model = Model(name("restroom-toilet", False), folder)
    ceramic = model.material("Warm gloss porcelain", (.88, .88, .81), .23)
    seat = model.material("Cream closed-cell seat ring", (.74, .73, .64), .38)
    water = model.material("Cool ceramic bowl bottom", (.43, .51, .48), .28)
    chrome = model.material("Chromed flush lever", (.64, .68, .70), .27, .70)
    round_corners(model, ceramic, (0., .023, -.023), (.320, .046, .524), .043)
    basin_shell(model, ceramic, [
        (.025, .146, .229, -.030), (.098, .110, .164, -.028),
        (.214, .130, .182, -.067), (.335, .191, .270, -.106),
        (.390, .202, .287, -.108), (.402, .193, .278, -.108),
        (.402, .157, .224, -.108), (.343, .142, .197, -.108),
        (.272, .058, .081, -.090),
    ])
    basin_shell(model, seat, [
        (.397, .184, .265, -.108), (.421, .189, .268, -.108),
        (.430, .178, .249, -.108), (.427, .141, .212, -.108),
        (.402, .139, .216, -.108),
    ])
    model.box(water, (0., .267, -.090), (.120, .013, .167))
    round_corners(model, ceramic, (0., .571, .251), (.381, .345, .289), .045)
    round_corners(model, ceramic, (0., .751, .254), (.407, .043, .310), .020)
    rod(model, ceramic, (0., .333, .120), (0., .419, .204), .071, .063, 16)
    rod(model, chrome, (-.133, .681, .109), (-.133, .681, .091), .017, .013, 8)
    model.box(chrome, (-.106, .681, .087), (.064, .013, .017))
    return model


def restroom_basin(folder):
    model = Model(name("restroom-basin", False), folder)
    ceramic = model.material("Pale glazed porcelain basin", (.85, .87, .82), .24)
    chrome = model.material("Chromed hot and cold fittings", (.65, .70, .71), .24, .64)
    drain = model.material("Drain shadow", (.091, .117, .113), .65)
    soap = model.material("Ivory soap bar", (.76, .66, .55), .69)
    model.box(ceramic, (0., .094, -.029), (.479, .188, .058))
    basin_shell(model, ceramic, [
        (.014, .147, .087, -.112), (.048, .180, .102, -.126),
        (.149, .249, .130, -.144), (.167, .258, .129, -.144),
        (.180, .247, .123, -.143), (.180, .192, .091, -.155),
        (.149, .178, .082, -.155), (.080, .062, .028, -.145),
    ])
    model.box(ceramic, (0., .074, -.143), (.133, .012, .062))
    axle(model, drain, (0., .083, -.142), 1, .015, .008, 12)
    model.box(ceramic, (0., .181, -.041), (.486, .022, .082))
    for x in (-.105, .105):
        round_corners(model, chrome, (x, .207, -.039), (.040, .039, .042), .008)
        model.box(chrome, (x, .233, -.046), (.069, .015, .025))
    up = ((0., .193, -.036), (0., .263, -.040), (0., .284, -.070),
          (0., .272, -.118), (0., .252, -.122))
    for a, b in zip(up, up[1:]):
        rod(model, chrome, a, b, .011, .011, 8)
    round_corners(model, soap, (.184, .203, -.066), (.060, .022, .039), .008)
    return model


def notice(folder, deco):
    background = (84, 43, 44) if deco else INK
    warm = (237, 220, 173)
    image = Image.new("RGB", (768, 384), warm)
    draw = ImageDraw.Draw(image)
    draw.rectangle((9, 9, 759, 375), outline=background, width=5)
    draw.rectangle((19, 19, 748, 121), fill=background)
    prairie_mark(draw, (78, 71), 31)
    label(draw, "PRAIRIE POST", (391, 63), 53, CREAM)
    draw.line((221, 99, 560, 99), fill=BRONZE, width=4)
    for x, title, details in [
        (145, "LOBBY", ("DAY SERVICE", "FORMS & SEATING")),
        (383, "PARCELS", ("CHECK THE LABEL", "TAKE TO COUNTER")),
        (621, "COLLECTION", ("LOCKERS IN LOBBY", "MATCH YOUR NUMBER")),
    ]:
        draw.rounded_rectangle((x-104, 149, x+104, 348), 9,
                               fill=(249, 235, 204), outline=(147, 109, 65), width=3)
        draw.rectangle((x-77, 166, x+77, 172), fill=background)
        label(draw, title, (x, 209), 30, background)
        for i, text in enumerate(details):
            label(draw, text, (x, 262 + i*31), 19, (63, 60, 51))
    image.resize((512, 256), Image.Resampling.LANCZOS).save(folder / f"{name('noticeboard', deco)}.png")


def landscape(folder):
    """Illustrate an original rural view with a dry, layered paint texture."""
    image = Image.new("RGB", (768, 452), (233, 218, 181))
    draw = ImageDraw.Draw(image)
    rng = Random(18635)
    for y in range(360):
        draw.line((1, y, 767, y), fill=(101 + y//4, 151 + y//6, 174 - y//13))
    for x, y, w in ((92, 103, 151), (384, 86, 198), (593, 129, 104)):
        draw.ellipse((x, y, x + w, y + 23), fill=(226, 217, 173))
        draw.ellipse((x + w*.23, y - 16, x + w*.78, y + 21), fill=(226, 217, 173))
    draw.polygon([(0, 266), (83, 237), (174, 239), (267, 221), (377, 245),
                  (484, 220), (629, 231), (768, 198), (768, 452), (0, 452)],
                 fill=(98, 121, 92))
    draw.polygon([(0, 287), (121, 255), (253, 277), (410, 234), (548, 282),
                  (768, 234), (768, 452), (0, 452)], fill=(129, 143, 93))
    draw.polygon([(0, 310), (206, 281), (306, 281), (494, 254), (768, 285),
                  (768, 452), (0, 452)], fill=(160, 146, 82))
    draw.polygon([(0, 401), (197, 344), (424, 310), (554, 259), (768, 288),
                  (768, 452), (0, 452)], fill=(180, 145, 72))
    draw.polygon([(341, 452), (481, 371), (555, 330), (624, 308), (768, 292),
                  (768, 452)], fill=(91, 113, 76))
    draw.line([(768, 312), (614, 334), (456, 382), (310, 452)], (216, 171, 103), 11)
    for i in range(8):
        y = 311 + i*16
        draw.line([(0, y), (145, y-20), (277, y-66), (389, 281 + i*4)],
                  ((134, 119, 65) if i%2 else (208, 170, 87)), 4 + i//2)
    # White farmhouse, red granary, silver silo, cottonwoods and roadside fence.
    draw.rectangle((476, 214, 533, 254), fill=(214, 198, 151))
    draw.polygon([(466, 218), (507, 186), (542, 217)], fill=(68, 81, 76))
    draw.rectangle((497, 231, 511, 252), fill=(82, 89, 71))
    draw.rectangle((544, 206, 561, 255), fill=(143, 151, 136))
    draw.ellipse((544, 191, 561, 211), fill=(178, 181, 154))
    draw.polygon([(562, 253), (562, 220), (576, 205), (590, 219), (590, 253)],
                 fill=(163, 80, 57))
    for x, y, radius in ((424, 225, 23), (442, 218, 17), (608, 229, 20), (629, 226, 16)):
        draw.line((x, y, x - 3, y + 32), fill=(70, 72, 49), width=4)
        draw.ellipse((x - radius, y - radius, x + radius, y + 10), fill=(70, 94, 63))
    draw.line(((522, 315), (600, 297), (664, 286), (739, 271)), (100, 83, 53), width=3)
    for x, y in ((522, 315), (590, 300), (643, 292), (697, 280), (739, 271)):
        draw.line((x, y-8, x-1, y+12), (105, 84, 56), width=4)
    for _ in range(16_000):
        x, y = rng.randrange(768), rng.randrange(452)
        rgb = image.getpixel((x, y))
        shift = rng.choice((-22, -10, 13, 24))
        tone = tuple(max(0, min(255, channel + shift)) for channel in rgb)
        draw.line((x, y, min(767, x + rng.randrange(1, 5)), y), tone)
    print_on_mat(folder, image, "FIRST LIGHT ON THE PRAIRIE", False)


def transit_print(folder):
    image = Image.new("RGB", (768, 452), (215, 174, 103))
    draw = ImageDraw.Draw(image)
    sky = (33, 72, 75)
    cloud = (229, 188, 116)
    draw.rectangle((0, 0, 767, 286), fill=sky)
    for width in (276, 229, 190, 152):
        draw.arc((546-width, 155-width, 546+width, 155+width), 196, 344, fill=(83, 114, 104), width=3)
    draw.ellipse((453, 65, 638, 250), fill=(234, 194, 115))
    draw.polygon([(0, 269), (202, 231), (536, 230), (691, 188), (768, 221),
                  (768, 452), (0, 452)], fill=(112, 126, 88))
    draw.polygon([(0, 283), (221, 245), (501, 260), (768, 233),
                  (768, 452), (0, 452)], fill=cloud)
    for i in range(12):
        x = i*104 - 175
        draw.polygon([(x, 452), (x+49, 452), (533+i*7, 255),
                      (525+i*7, 255)], fill=((169, 99, 63) if i % 2 else (136, 135, 80)))
    draw.polygon([(0, 386), (166, 332), (419, 315), (533, 262), (536, 268),
                  (435, 328), (196, 363), (0, 452)], fill=sky)
    draw.polygon([(249, 277), (306, 277), (306, 191), (290, 175), (269, 175),
                  (249, 196)], fill=(95, 55, 48))
    draw.polygon([(186, 277), (186, 218), (214, 194), (247, 219), (247, 277)],
                 fill=(165, 91, 62))
    for x in (199, 226):
        draw.rectangle((x, 237, x + 10, 257), fill=(223, 174, 101))
    rng = Random(18637)
    for _ in range(15_000):
        x, y = rng.randrange(768), rng.randrange(452)
        s = rng.choice((-9, -4, 6, 12))
        rgb = image.getpixel((x, y))
        image.putpixel((x, y), tuple(max(0, min(255, c+s)) for c in rgb))
    print_on_mat(folder, image, "PRAIRIE ROUTE", True)


def print_on_mat(folder, illustration, title, deco):
    background = (224, 204, 166) if deco else (231, 216, 182)
    image = Image.new("RGB", (840, 500), background)
    image.paste(illustration.resize((792, 426), Image.Resampling.LANCZOS), (24, 17))
    draw = ImageDraw.Draw(image)
    draw.rectangle((22, 15, 817, 444), outline=(120, 84, 53), width=2)
    label(draw, title, (420, 473), 27, (49, 62, 49))
    image.resize((1024, 512), Image.Resampling.LANCZOS).save(folder / f"{name('artwork', deco)}.png")


def writing_form(folder):
    image = Image.new("RGB", (256, 224), (237, 223, 186))
    draw = ImageDraw.Draw(image)
    draw.rectangle((10, 10, 245, 214), outline=INK, width=2)
    draw.rectangle((10, 10, 245, 50), fill=INK)
    prairie_mark(draw, (33, 31), 13)
    label(draw, "PARCEL ADDRESS", (146, 32), 19, CREAM)
    for y, section in ((77, "DELIVER TO"), (126, "STREET ADDRESS"), (173, "POSTAL DISTRICT")):
        label(draw, section, (124, y), 13, INK)
        draw.line((23, y + 17, 229, y + 17), fill=(103, 115, 92), width=2)
    image.resize((256, 256), Image.Resampling.LANCZOS).save(folder / "mailing-form.png")


def name(role, deco):
    return f"postal186-{role}{'-deco' if deco else ''}"


def inspect_bounds(path, width, depth):
    data = path.read_bytes()
    if unpack_from("<4sII", data) != (b"glTF", 2, len(data)):
        raise ValueError(f"Invalid GLB header in {path}")
    doc = json.loads(data[20:20 + unpack_from("<I", data, 12)[0]])
    accessors = [doc["accessors"][primitive["attributes"]["POSITION"]]
                 for primitive in doc["meshes"][0]["primitives"]]
    low = tuple(min(a["min"][i] for a in accessors) for i in range(3))
    high = tuple(max(a["max"][i] for a in accessors) for i in range(3))
    epsilon = .00002
    if (abs(low[1]) > epsilon or low[0] < -width/2 - epsilon or high[0] > width/2 + epsilon
            or low[2] < depth[0] - epsilon or high[2] > depth[1] + epsilon):
        raise ValueError(f"{path.name} exceeds its placement envelope: {low}, {high}")
    return {"minimum_m": low, "maximum_m": high}


def strip_unused_image_arrays(doc):
    if not doc["images"]:
        for field in ("images", "textures", "samplers"):
            del doc[field]


def build(folder, out):
    materials(folder)
    writing_form(folder)
    landscape(folder)
    transit_print(folder)
    built = {}

    def export(model, width, depth):
        model.write(out, configure_scene=strip_unused_image_arrays)
        built[model.name] = inspect_bounds(out / f"{model.name}.glb", width, depth)

    for deco in (False, True):
        notice(folder, deco)
        export(waiting_bench(folder, deco), 1.86, (-.31, .29))
        export(writing_desk(folder, deco), .94, (-.47, .47))
        export(staff_cabinet(folder, deco), .94, (-.47, .47))
        export(wall_frame(folder, "noticeboard", deco), .94, (-.07, 0.))
        export(wall_frame(folder, "artwork", deco), .94, (-.07, 0.))
    export(restroom_toilet(folder), .48, (-.40, .42))
    export(restroom_basin(folder), .56, (-.28, 0.))
    return built


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--report", type=Path, help="Optional build bounds and source prints")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        report = build(scratch, args.out)
        if args.report:
            args.report.mkdir(parents=True, exist_ok=True)
            (args.report / "bounds.json").write_text(json.dumps(report, indent=2) + "\n",
                                                     encoding="utf-8")
            for deco in (False, True):
                for role in ("noticeboard", "artwork"):
                    filename = f"{name(role, deco)}.png"
                    (args.report / filename).write_bytes((scratch / filename).read_bytes())
