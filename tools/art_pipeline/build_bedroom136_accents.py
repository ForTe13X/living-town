"""Author the original v136 lamps and nightstands at the existing fitted scale.

Both catalogs use 12 scenes in school, form, then tone order. School order is
Arts and Crafts, Art Deco, Bauhaus. Floor lights are ambient or task, stands
are open or enclosed. All fronts face -Z with Y=0 at the signed floor mount.
Every stand reserves the rear lamp mount at (0, .543, .105) for a lamp
scaled to at most 0.60. Other objects occupy the forward part of the deck.
"""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_focal_furniture import slab
from build_gallery_fittings import rod
from build_living128_decor import book, bowl, substrate
from build_parlor_seating import circle_part


DECK = .543
SCHOOLS = ("Arts and Crafts", "Art Deco", "Bauhaus")
# Each row specifies the body, smaller accent, shade, timber and surface trim.
TONES = (
    (
        ("Honey and celadon", (.245, .354, .257), (.487, .267, .125),
         (.93, .82, .59), (.81, .530, .278), (.247, .132, .059)),
        ("Smoked oak and iron red", (.474, .224, .135), (.252, .338, .355),
         (.88, .76, .59), (.471, .316, .194), (.146, .091, .049)),
    ),
    (
        ("Petrol and champagne", (.071, .215, .227), (.366, .587, .486),
         (.86, .94, .81), (.465, .355, .230), (.251, .140, .048)),
        ("Oxblood and peach", (.385, .104, .132), (.728, .428, .343),
         (.98, .82, .72), (.488, .258, .171), (.223, .081, .061)),
    ),
    (
        ("Chalk and vermilion", (.738, .755, .697), (.674, .166, .108),
         (.89, .92, .85), (.725, .746, .697), (.106, .150, .161)),
        ("Ochre and graphite", (.285, .351, .346), (.772, .500, .142),
         (.93, .89, .74), (.376, .398, .365), (.081, .125, .134)),
    ),
)


def maps(folder):
    def oak(x, y):
        split = sin(y * .036 + x * .021) + .6 * sin(y * .087 - x * .037)
        pore = max(0, sin(x * 1.94 + split) - .61)
        return 10 * sin(x * .42 + 1.6 * split) - 21 * pore

    def walnut(x, y):
        wave = sin(y * .066 - x * .051) + .64 * sin(y * .031 + x * .045)
        return 13 * cos(x * .36 + 2.12 * wave) + 5 * sin(.92 * x + wave)

    def linen(x, y):
        return 8 * cos(x * 1.68) + 5 * sin(y * 1.90) + 3 * cos(x * 3.26 + y * 3.7)

    def striation(x, y):
        return 5 * sin(x * .14 + y * 2.34) + 4 * cos(y * 1.07)

    for name, colour, variation, seed in (
        ("136-oak", (217, 199, 173), oak, 3890),
        ("136-walnut", (201, 179, 151), walnut, 6360),
        ("136-linen", (239, 234, 217), linen, 4861),
        ("136-steel", (209, 211, 209), striation, 8725),
    ):
        substrate((256, 288), colour, seed, variation).save(
            folder / f"{name}.jpg", quality=94, subsampling=0
        )


class TexturedCatalog(Model):
    def __init__(self, name, inputs):
        super().__init__(name, inputs)
        self.texture_refs = {}

    def texture(self, filename):
        if filename not in self.texture_refs:
            self.texture_refs[filename] = super().texture(filename)
        return self.texture_refs[filename]


def palette(model, school, tone):
    name, body, accent, shade, wood, outline = TONES[school][tone]
    suffix = f"{SCHOOLS[school]} {name}"
    timber_map = ["136-oak.jpg", "136-walnut.jpg", None][school]
    brass = (.57, .38, .16) if tone == 0 else (.45, .30, .135)
    lacquer = [.62, .38, .53][school]
    metal = [(.37, .286, .18), brass, (.304, .351, .35)][school]
    return {
        "wood": model.material(f"{suffix} casework", wood, .53, base=timber_map),
        "dark": model.material(f"{suffix} shadowed trim", outline, .70, base=timber_map),
        "body": model.material(f"{suffix} enamel and glazed surface", body, lacquer),
        "accent": model.material(f"{suffix} complementary enamel", accent, .57),
        "shade": model.material(f"{suffix} light diffuser", shade,
                               [.88, .39, .50][school],
                               base="136-linen.jpg" if school == 0 else None),
        "metal": model.material(f"{suffix} fittings", metal, .50, .65,
                               base="136-steel.jpg"),
        "paper": model.material("Cream laid paper", (.88, .808, .675), .94),
        "cloth": model.material(f"{suffix} cloth bindings", accent, .91, base="136-linen.jpg"),
        "vessel": model.material(f"{suffix} stoneware slip", shade, .61),
    }


def wood_base(model, p, dimensions):
    width, depth = dimensions
    slab(model, p["dark"], .023, width, depth, .016, .023)
    slab(model, p["wood"], .041, width - .014, depth - .012, .017, .018)


def lathe(model, mat, profile, center=(0, 0, 0), sides=20):
    circle_part(model, mat, center, profile, sides)


def tube(model, mat, path, radius=.009):
    for a, b in pairwise(path):
        rod(model, mat, a, b, radius, radius, 10)


def linen_lamp(model, p):
    wood_base(model, p, (.200, .177))
    lathe(model, p["body"], [
        (.042, .063, .059), (.064, .081, .078), (.103, .078, .076),
        (.144, .071, .069), (.189, .046, .045), (.206, .038, .037),
    ])
    lathe(model, p["accent"], [(.073, .080, .077), (.083, .080, .077)])
    lathe(model, p["metal"], [(.200, .023, .023), (.279, .019, .019)], sides=12)
    lathe(model, p["shade"], [
        (.255, .121, .105), (.268, .120, .104), (.355, .088, .077),
        (.414, .066, .062),
    ], sides=24)
    for y, radius, depth in [(.254, .122, .107), (.413, .067, .063)]:
        lathe(model, p["dark"], [(y, radius, depth), (y + .008, radius, depth)], sides=24)
    rod(model, p["metal"], (.032, .224, -.025), (.032, .196, -.036), .003, .003, 8)


def reading_lantern(model, p):
    wood_base(model, p, (.224, .197))
    # An open front gives the reader a broad luminous rectangle. The stepped
    # wooden shell masks its upper and rear face from the other side of the bedroom.
    model.box(p["shade"], (0, .194, -.026), (.150, .271, .092))
    model.box(p["body"], (0, .189, .048), (.170, .267, .043))
    for x in (-.081, .081):
        for z in (-.078, .064):
            model.box(p["wood"], (x, .202, z), (.023, .324, .025))
            model.box(p["accent"], (x, .081, z - .014), (.014, .019, .003))
    slab(model, p["wood"], .376, .207, .186, .013, .027)
    slab(model, p["dark"], .385, .195, .174, .012, .009)
    tube(model, p["metal"], [(-.048, .386, .009), (-.036, .453, .009),
                            (.036, .453, .009), (.048, .386, .009)], .008)
    model.box(p["wood"], (0, .183, -.078), (.150, .013, .011))
    model.box(p["vessel"], (0, .325, -.084), (.119, .023, .010))


def deco_globe(model, p):
    for y, width, depth, thickness, role in [
        (.027, .213, .197, .027, "dark"), (.046, .194, .181, .022, "metal"),
        (.080, .160, .144, .037, "body"), (.114, .127, .115, .039, "body"),
        (.151, .095, .086, .040, "body"),
    ]:
        slab(model, p[role], y, width, depth, .022, thickness)
    model.box(p["body"], (0, .183, 0), (.083, .105, .078))
    for x in (-.023, 0, .023):
        model.box(p["metal"], (x, .182, -.040), (.008, .099, .007))
    lathe(model, p["metal"], [(.221, .043, .043), (.245, .057, .057)], sides=16)
    lathe(model, p["shade"], [
        (.239, .054, .054), (.264, .080, .080), (.299, .100, .100),
        (.339, .103, .103), (.381, .087, .087), (.416, .056, .056),
        (.432, .018, .018),
    ], sides=24)


def deco_fan(model, p):
    slab(model, p["dark"], .029, .221, .160, .022, .029)
    slab(model, p["metal"], .042, .195, .145, .020, .014)
    model.box(p["body"], (0, .122, .021), (.073, .163, .065))
    slab(model, p["metal"], .212, .129, .105, .022, .018)
    # Each successive section opens toward the face. Viewed in silhouette
    # its two upper shoulders flank the distinctly narrower neck.
    lathe(model, p["shade"], [
        (.199, .033, .027), (.224, .060, .032), (.272, .096, .042),
        (.323, .119, .051), (.377, .122, .047), (.410, .100, .036),
        (.420, .077, .029),
    ], (0, 0, -.040), 24)
    for x in (-.091, -.050, 0, .050, .091):
        end_y = .414 - .31 * abs(x)
        tube(model, p["metal"], [(x * .21, .210, -.069),
                                (x * .75, .309, -.088), (x, end_y, -.076)],
             .0038)
    slab(model, p["body"], .060, .136, .082, .012, .015)


def ambient_tube(model, p):
    slab(model, p["dark"], .026, .219, .190, .035, .026)
    slab(model, p["body"], .041, .212, .181, .033, .016)
    for x in (-.070, .070):
        tube(model, p["metal"], [(x, .038, .027), (x, .273, .027),
                                (x * .76, .310, .017)], .009)
    tube(model, p["metal"], [(-.055, .310, .017), (.055, .310, .017)], .008)
    lathe(model, p["accent"], [(.310, .051, .051), (.336, .067, .067)], sides=16)
    lathe(model, p["shade"], [
        (.334, .062, .061), (.355, .087, .086), (.391, .099, .098),
        (.424, .090, .089), (.453, .067, .066), (.469, .029, .028),
    ], sides=24)
    model.box(p["accent"], (.066, .046, -.050), (.035, .009, .020))


def task_hood(model, p):
    slab(model, p["dark"], .029, .235, .216, .021, .029)
    slab(model, p["body"], .043, .219, .200, .019, .014)
    support = (-.057, .046, .060)
    tube(model, p["metal"], [support, (-.057, .301, .060), (-.050, .338, .054),
                            (-.026, .363, .035), (.026, .369, .013)], .010)
    rod(model, p["metal"], (.026, .369, .013), (.026, .361, -.036), .010, .010)
    # The folded back carries the adjustable hood. The visible opaline
    # reflector points downward and out of the front edge of the lamp.
    outer = [(-.114, .308, -.107), (.114, .308, -.107), (.087, .373, -.019), (-.087, .373, -.019)]
    back = [(-.087, .373, -.019), (.087, .373, -.019), (.071, .349, .048), (-.071, .349, .048)]
    model.quad(p["accent"], outer[::-1])
    model.quad(p["accent"], back[::-1])
    model.quad(p["shade"], [(.104, .302, -.104), (.078, .361, -.019),
                           (-.078, .361, -.019), (-.104, .302, -.104)])
    for x in (-1, 1):
        cheek = [(x * .114, .308, -.107), (x * .087, .373, -.019),
                 (x * .071, .349, .048), (x * .095, .291, -.097)]
        model.quad(p["body"], cheek[::-1] if x < 0 else cheek)
        model.box(p["dark"], (x * .080, .348, .009), (.014, .027, .025))
    tube(model, p["metal"], [(-.111, .305, -.107), (.111, .305, -.107)], .004)


def drawer(model, p, y, width, height, z):
    model.box(p["dark"], (0, y, z + .018), (width + .011, height + .012, .039))
    model.box(p["wood"], (0, y, z), (width, height, .018))
    for x in (-width * .18, width * .18):
        rod(model, p["metal"], (x, y, z - .006), (x, y, z - .020), .007, .007, 8)
    rod(model, p["metal"], (-width * .24, y, z - .019),
        (width * .24, y, z - .019), .0055, .0055)


def stand_top(model, p, width, depth, radius=.012):
    slab(model, p["dark"], DECK - .021, width - .012, depth - .012, radius, .014)
    slab(model, p["wood"], DECK, width, depth, radius, .022)


def reading_group(model, p, x, z, count=2):
    for i in range(count):
        book(model, p["cloth"] if i % 2 == 0 else p["accent"], p["paper"],
             x + .007 * i, DECK + .02 * i, z - .006 * i,
             .146 - .012 * i, .020, .103 - .008 * i)
    model.box(p["paper"], (x, DECK + .02 * count + .001, z - .022), (.077, .002, .009))


def small_pottery(model, p, x, z):
    bowl(model, p["body"], p["vessel"], (x, DECK, z), .049, .026)
    lathe(model, p["accent"], [
        (0, .023, .023), (.011, .026, .026), (.048, .024, .024),
        (.063, .012, .012), (.071, .016, .016),
    ], (x + .008, DECK, z + .102), sides=16)


def stationery(model, p, x, z):
    model.box(p["accent"], (x, DECK + .007, z), (.166, .014, .112))
    model.box(p["paper"], (x - .009, DECK + .017, z), (.136, .007, .093))
    for spacing in (-.025, -.007, .011):
        model.box(p["dark"], (x - .012, DECK + .021, z + spacing), (.078, .001, .0017))
    rod(model, p["metal"], (x - .040, DECK + .025, z - .045),
        (x + .055, DECK + .025, z - .032), .0032, .0032, 8)


def pegged_stand(model, p):
    for x in (-.178, .178):
        for z in (-.145, .145):
            model.box(p["wood"], (x, .255, z), (.043, .510, .040))
            model.box(p["dark"], (x, .153, z - .020), (.019, .019, .008))
        model.box(p["wood"], (x, .175, 0), (.033, .037, .286))
    model.box(p["wood"], (0, .172, 0), (.339, .030, .300))
    model.box(p["dark"], (0, .454, .124), (.347, .069, .061))
    drawer(model, p, .449, .322, .078, -.155)
    stand_top(model, p, .442, .380)
    reading_group(model, p, -.089, -.040, 3)
    small_pottery(model, p, .105, -.098)


def slatted_cupboard(model, p):
    for x in (-.177, .177):
        for z in (-.129, .129):
            model.box(p["wood"], (x, .253, z), (.041, .506, .047))
    model.box(p["wood"], (0, .271, .029), (.346, .421, .276))
    model.box(p["dark"], (0, .293, -.124), (.329, .365, .036))
    model.box(p["wood"], (0, .295, -.143), (.307, .327, .025))
    for x in (-.116, -.068, -.020, .028, .076, .124):
        model.box(p["dark"], (x, .291, -.156), (.020, .269, .007))
    rod(model, p["metal"], (.112, .315, -.158), (.112, .315, -.181), .012, .010)
    stand_top(model, p, .426, .364, .013)
    small_pottery(model, p, -.091, -.098)
    stationery(model, p, .086, -.043)


def waterfall_stand(model, p):
    sections = [(.025, .156, .184), (.360, .155, .190), (.436, .143, .190),
                (.480, .119, .180), (.510, .071, .154)]
    for side in (-1, 1):
        for (y1, i1, o1), (y2, i2, o2) in pairwise(sections):
            f = [(side * i1, y1, -.156), (side * o1, y1, -.156),
                 (side * o2, y2, -.156), (side * i2, y2, -.156)]
            b = [(x, y, .156) for x, y, _ in f]
            faces = [f, b[::-1], [f[1], b[1], b[2], f[2]], [b[0], f[0], f[3], b[3]]]
            for face in faces:
                model.quad(p["wood"], face[::-1] if side > 0 else face)
            rod(model, p["metal"], (side * (i1 + o1) * .5, y1, -.159),
                (side * (i2 + o2) * .5, y2, -.159), .004, .004, 8)
        model.box(p["dark"], (side * .170, .015, 0), (.041, .030, .311))
    model.box(p["body"], (0, .167, 0), (.353, .026, .309))
    drawer(model, p, .451, .234, .064, -.150)
    stand_top(model, p, .443, .377, .034)
    reading_group(model, p, -.090, -.043)
    small_pottery(model, p, .103, -.098)


def stepped_chest(model, p):
    for y, width, depth, thick in [
        (.032, .423, .350, .032), (.056, .399, .332, .025), (.081, .373, .314, .026),
    ]:
        slab(model, p["dark"] if y != .056 else p["metal"], y, width, depth, .023, thick)
    model.box(p["wood"], (0, .303, .020), (.344, .444, .311))
    for y in (.207, .414):
        model.box(p["body"], (0, y, -.135), (.324, .182, .036))
        for x in (-.124, -.090, -.056, -.022, .012, .046, .080, .114):
            rod(model, p["accent"], (x, y - .067, -.154), (x, y + .067, -.154),
                .0066, .0066, 8)
        model.box(p["metal"], (0, y, -.168), (.091, .026, .022))
    stand_top(model, p, .440, .380, .028)
    stationery(model, p, -.087, -.043)
    small_pottery(model, p, .101, -.098)


def tubular_stand(model, p):
    for x in (-.172, .172):
        tube(model, p["metal"], [
            (x, .011, -.151), (x, .011, .108), (x, .027, .138),
            (x, .059, .152), (x, .459, .152), (x, .489, .125),
            (x, .509, .097), (x, .509, -.146),
        ], .011)
        model.box(p["dark"], (x, .008, -.115), (.038, .016, .048))
        model.box(p["dark"], (x, .008, .097), (.038, .016, .048))
    model.box(p["accent"], (0, .227, .050), (.366, .031, .233))
    model.box(p["body"], (0, .265, .139), (.356, .045, .017))
    stand_top(model, p, .421, .373, .018)
    stationery(model, p, -.087, -.045)
    reading_group(model, p, .089, -.043)


def folded_stand(model, p):
    for x in (-.150, .150):
        model.box(p["dark"], (x, .026, 0), (.084, .052, .323))
    model.box(p["body"], (0, .302, .024), (.375, .436, .300))
    model.box(p["dark"], (0, .300, -.133), (.351, .417, .028))
    for y, top, bottom in [(.216, .283, .091), (.398, .478, .327)]:
        model.box(p["accent"], (0, y, -.150), (.325, top - bottom, .018))
        model.box(p["dark"], (-.093, y + .026, -.164), (.104, .019, .013))
        model.box(p["metal"], (-.093, y + .031, -.172), (.097, .010, .009))
    stand_top(model, p, .436, .377, .010)
    stationery(model, p, .076, -.043)
    small_pottery(model, p, -.103, -.098)


LAMPS = (
    ("Turned linen shade", linen_lamp),
    ("Directional oak lantern", reading_lantern),
    ("Stepped opal globe", deco_globe),
    ("Ribbed fan shade", deco_fan),
    ("Upright opal tube frame", ambient_tube),
    ("Folded task hood", task_hood),
)
STANDS = (
    ("Pegged open stand", pegged_stand),
    ("Slatted bedside cupboard", slatted_cupboard),
    ("Open waterfall stand", waterfall_stand),
    ("Stepped fluted chest", stepped_chest),
    ("Tubular cantilever stand", tubular_stand),
    ("Folded bedside pedestal", folded_stand),
)


def catalog(name, folder, output, forms):
    model = TexturedCatalog(name, folder)
    references = []
    for index, (form, make) in enumerate(forms):
        school = index // 2
        first, second = (palette(model, school, tone) for tone in range(2))
        make(model, first)
        references.append((form, school, {material: second[role] for role, material in first.items()}))

    def scenes(doc):
        primitives = doc["meshes"][0]["primitives"]
        doc["meshes"], doc["nodes"], doc["scenes"] = [], [], []
        for form, school, materials in references:
            group = [p for p in primitives if p["material"] in materials]
            for tone in range(2):
                name = f"{SCHOOLS[school]} / {form} / {TONES[school][tone][0]}"
                entries = [dict(p, material=materials[p["material"]]) for p in group] if tone else group
                index = len(doc["meshes"])
                doc["meshes"].append({"name": name, "primitives": entries})
                doc["nodes"].append({"name": name, "mesh": index})
                doc["scenes"].append({"name": name, "nodes": [index]})

    model.write(output, configure_scene=scenes)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="bedroom136-maps-") as directory:
        folder = Path(directory)
        maps(folder)
        catalog("bedroom136-floor-lamps", folder, output, LAMPS)
        catalog("bedroom136-nightstands", folder, output, STANDS)


if __name__ == "__main__":
    main()
