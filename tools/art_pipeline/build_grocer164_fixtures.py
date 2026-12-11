"""Build the compound grocer's empty sales fixtures and receiving bench.

Models stand at Y=0 and face local -Z. Sales stock rests at Y=.420/.960
within centered .640 × .380 m rectangles. The receiving deck carries
stock at (0, .850, -.050) within a .660 × .400 m rectangle.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_retail154_sales import (
    clip, finish, front_card, horizontal_area, label, stream, surface_maps,
)
from build_workshop157_bench import enamel, finish as bake_material, mapped


SALES_SUPPORTS = ((.420, .640, .380, 0.), (.960, .640, .380, 0.))
RECEIVING_SUPPORTS = ((.850, .660, .400, -.050),)
CLEARANCE = .280
EPSILON = .00002


def round_corners(model, material, center, size, corner):
    """A board or plinth with a rounded-looking chamfer in plan."""
    x, y, z = center
    w, h, d = (axis / 2 for axis in size)
    j = corner
    plan = [(-w + j, d), (w - j, d), (w, d - j), (w, -d + j),
            (w - j, -d), (-w + j, -d), (-w, -d + j), (-w, d - j)]
    low = [(x + a, y - h, z + b) for a, b in plan]
    high = [(x + a, y + h, z + b) for a, b in plan]
    for i, next_i in enumerate((*range(1, 8), 0)):
        model.quad(material, (low[i], low[next_i], high[next_i], high[i]))
    for indices in ((0, 1, 4, 5), (1, 2, 3, 4), (5, 6, 7, 0)):
        model.quad(material, tuple(high[i] for i in indices))
        model.quad(material, tuple(low[i] for i in reversed(indices)))


def price_channel(model, frame, card, elevation, width):
    # Tilt towards the customer and up into the game's camera. The channel
    # and its mounting sit in front of the required central support rectangle.
    lo, hi = -width / 2, width / 2
    a, b = (lo, elevation - .037, -.290), (hi, elevation - .037, -.290)
    c, d = (hi, elevation + .018, -.214), (lo, elevation + .018, -.214)
    e, f, g, h = [(x, elevation - .053, z) for x, _, z in (a, b, c, d)]
    for face in ((a, d, c, b), (e, f, g, h), (f, e, a, b),
                 (h, g, c, d), (e, h, d, a), (g, f, b, c)):
        model.quad(frame, face)
    for offset in (-.202, .202):
        left, right = offset - .101, offset + .101
        bottom, top = elevation - .030, elevation + .013
        model.quad(card, ((right, bottom, -.285), (left, bottom, -.285),
                          (left, top, -.226), (right, top, -.226)))


def tray(model, deck, surround, stop, elevation):
    model.box(deck, (0., elevation - .017, 0.), (.640, .034, .380))
    for x in (-.363, .363):
        round_corners(model, surround, (x, elevation + .011, .015),
                      (.080, .061, .476), .012)
    model.box(surround, (0., elevation + .014, .227), (.653, .064, .069))
    model.box(stop, (0., elevation + .007, -.202), (.648, .025, .024))
    model.box(surround, (0., elevation - .030, -.195), (.711, .057, .040))


def compact(folder):
    model = Model('grocer164-produce-compact', folder)
    timber = finish(model, 'Honey stained pine rails', 'grocer-pine')
    slats = finish(model, 'Pale sanded produce trays', 'grocer-maple')
    enamel_green = mapped(model, 'Spruce powder coat', 'grocer-spruce', metallic=0.)
    dark = model.material('Natural rubber shoes', (.059, .075, .055), .88)
    screw = model.material('Bronzed fasteners', (.303, .217, .118), .43, .59)
    category = label(model, folder, 'pine-produce-label', 'PRODUCE', (240, 233, 195), (51, 82, 59))

    for x in (-.369, .369):
        for z, top in ((-.210, .907), (.230, 1.094)):
            round_corners(model, dark, (x, .012, z), (.076, .024, .077), .010)
            round_corners(model, timber, (x, (.024 + top) / 2, z),
                          (.052, top - .024, .054), .006)
        for z in (-.144, -.072, 0., .072, .144):
            model.box(timber, (x, .220, z), (.040, .217, .047))
        for elevation in (.089, .315):
            model.box(timber, (x, elevation, .014), (.053, .050, .482))
        for elevation, z in ((.063, -.245), (.349, -.248), (.882, -.247)):
            model.box(screw, (x, elevation, z), (.013, .013, .009))

    model.box(enamel_green, (0., .105, -.226), (.695, .077, .039))
    model.box(timber, (0., .291, .234), (.705, .085, .042))
    for y in (.420, .960):
        tray(model, slats, timber, enamel_green, y)
        price_channel(model, enamel_green, category, y, .708)

    model.box(enamel_green, (0., 1.046, .233), (.744, .103, .031))
    front_card(model, category, 0., 1.046, .216, .348, .074)
    round_corners(model, timber, (0., 1.110, .234), (.790, .028, .069), .011)
    for x in (-.342, .342):
        model.box(screw, (x, 1.024, .214), (.021, .022, .011))
    return model


def extended(folder):
    model = Model('grocer164-produce-extended', folder)
    oak = finish(model, 'Quarter sawn oak case', 'grocer-oak')
    liners = finish(model, 'Removable charcoal tray liner', 'grocer-liner')
    painted = mapped(model, 'Deep spruce cabinet enamel', 'grocer-spruce', metallic=0.)
    edge = model.material('Satin anodized edge rails', (.328, .308, .235), .49, .67)
    dark = model.material('Recessed cabinet toe kick', (.049, .064, .055), .87)
    paper = model.material('Unbleached produce bags', (.729, .607, .378), .83)
    category = label(model, folder, 'oak-produce-label', 'PRODUCE', (44, 65, 52), (233, 222, 177))

    round_corners(model, dark, (0., .031, .018), (.724, .062, .455), .026)
    round_corners(model, painted, (0., .183, .013), (.798, .242, .509), .035)
    round_corners(model, oak, (0., .323, .009), (.813, .048, .545), .037)
    for x in (-.254, 0., .254):
        round_corners(model, oak, (x, .174, -.245), (.241, .174, .024), .009)
        model.box(painted, (x, .223, -.259), (.143, .021, .010))
        model.box(edge, (x, .224, -.266), (.080, .012, .007))

    for x in (-.370, .370):
        round_corners(model, oak, (x, .720, .228), (.088, .773, .112), .014)
        model.box(painted, (x, .677, .151), (.072, .491, .043))
        for y in (.510, .786):
            model.box(edge, (x, y, .126), (.029, .024, .012))
    for y in (.512, .870):
        model.box(painted, (0., y, .247), (.669, .069, .036))

    for y in (.420, .960):
        tray(model, liners, oak, edge, y)
        price_channel(model, edge, category, y, .704)
        model.box(painted, (0., y - .082, .225), (.729, .066, .072))

    round_corners(model, oak, (0., 1.124, .241), (.811, .042, .098), .019)
    model.box(edge, (0., 1.088, .220), (.409, .082, .021))
    front_card(model, category, 0., 1.087, .208, .377, .067)
    rod(model, paper, (-.282, 1.054, .233), (-.145, 1.054, .233), .028, .028, 10)
    rod(model, edge, (-.299, 1.054, .233), (-.127, 1.054, .233), .007, .007, 8)
    model.box(edge, (-.297, 1.055, .251), (.015, .073, .025))
    return model


def receiving(folder):
    model = Model('grocer164-receiving', folder)
    frame = mapped(model, 'Spruce enamel square tube', 'grocer-spruce', metallic=0.)
    clean = mapped(model, 'Food-safe worktop and back strip', 'grocer-worktop', metallic=0.)
    trim = model.material('Satin galvanized tray trim', (.479, .526, .493), .52, .68)
    dark = model.material('Adjustable rubber feet', (.055, .068, .060), .85)
    kraft = model.material('Folded corrugated kraft', (.475, .297, .128), .93)
    kraft_edge = model.material('Exposed corrugation', (.318, .213, .106), .91)
    paper = model.material('Receiving tally sheet', (.789, .782, .638), .89)
    bin_label = label(model, folder, 'dock-receiving-label', 'RECEIVING', (228, 236, 214), (54, 83, 71))

    for x in (-.365, .365):
        for z in (-.263, .254):
            round_corners(model, dark, (x, .013, z), (.086, .026, .081), .012)
            model.box(frame, (x, .406, z), (.046, .760, .049))
        model.box(trim, (x, .796, 0.), (.054, .058, .589))
        model.box(frame, (x, .267, .029), (.049, .045, .537))
    for z in (-.261, .254):
        model.box(trim, (0., .794, z), (.755, .064, .056))
    model.box(frame, (0., .264, .270), (.718, .048, .044))

    round_corners(model, clean, (0., .827, -.012), (.827, .046, .630), .028)
    model.box(trim, (0., .805, -.313), (.763, .022, .017))
    model.box(trim, (0., .881, .272), (.790, .075, .036))
    for x in (-.367, .367):
        model.box(frame, (x, .980, .275), (.044, .234, .058))
    model.box(frame, (0., 1.067, .269), (.724, .059, .046))
    model.box(trim, (0., 1.073, .240), (.461, .072, .018))
    front_card(model, bin_label, 0., 1.073, .230, .418, .059)

    # A fixed tally clipboard on the rear strip and a shallow open recycling
    # bay of folded box flats below the receiving surface.
    model.box(trim, (.263, .951, .249), (.136, .171, .018))
    model.box(paper, (.263, .945, .237), (.108, .141, .010))
    model.box(frame, (.263, 1.006, .226), (.070, .023, .025))
    for y in (.908, .932, .956):
        model.box(frame, (.263, y, .231), (.068, .004, .003))
    round_corners(model, trim, (0., .265, .031), (.677, .037, .497), .018)
    model.box(frame, (0., .303, -.206), (.677, .071, .030))
    model.box(frame, (0., .325, .263), (.674, .117, .031))
    for x in (-.326, .326):
        model.box(frame, (x, .322, .028), (.026, .100, .475))
    for n in range(4):
        y = .295 + n * .017
        model.box(kraft, (-.020 + n * .008, y, .056), (.435, .012, .291))
        model.box(kraft_edge, (-.020 + n * .008, y, -.089), (.435, .010, .009))
    return model


def deck_region(polygon, width, depth, center):
    return clip(clip(polygon, 0, -width / 2, width / 2),
                2, center - depth / 2, center + depth / 2)


def audit(path, supports, envelope, top):
    data = path.read_bytes()
    assert unpack_from('<4sII', data) == (b'glTF', 2, len(data))
    json_size, chunk = unpack_from('<I4s', data, 12)
    assert chunk == b'JSON'
    doc = json.loads(data[20:20 + json_size])
    assert len(doc['meshes']) == 1 and set(doc['nodes'][0]) == {'mesh', 'name'}
    payload = data[28 + json_size:]
    vertices, faces = [], []
    for primitive in doc['meshes'][0]['primitives']:
        points = stream(doc, payload, primitive['attributes']['POSITION'], '<3f')
        indices = [index for (index,) in stream(doc, payload, primitive['indices'], '<H')]
        vertices.extend(points)
        faces.extend([points[i] for i in indices[n:n + 3]] for n in range(0, len(indices), 3))
    axes = tuple(zip(*vertices))
    minimum, maximum = list(map(min, axes)), list(map(max, axes))
    assert abs(minimum[1]) < EPSILON and maximum[1] <= top + EPSILON, (path.name, minimum, maximum)
    for axis, bound in zip((0, 2), envelope):
        assert max(abs(minimum[axis]), abs(maximum[axis])) <= bound + EPSILON, (path.name, minimum, maximum)
    assert 0 < len(faces) < 1600, (path.name, len(faces))
    decks = []
    for y, width, depth, center in supports:
        area = sum(horizontal_area(deck_region(face, width, depth, center))
                   for face in faces if all(abs(p[1] - y) < EPSILON for p in face))
        assert abs(area - width * depth) < EPSILON, (path.name, y, area)
        for face in faces:
            interior = deck_region(face, width - 2 * EPSILON, depth - 2 * EPSILON, center)
            assert not clip(interior, 1, y + EPSILON, y + CLEARANCE), (path.name, y, face)
        decks.append({'center': [0., y, center], 'size': [width, depth],
                      'area_m2': round(area, 6), 'clearance_m': CLEARANCE})
    assert all('uri' not in image for image in doc['images'])
    return {'triangles': len(faces), 'min_m': [round(point, 6) for point in minimum],
            'max_m': [round(point, 6) for point in maximum], 'supports': decks,
            'embedded_images': len(doc['images']), 'sha256': sha256(data).hexdigest()}


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT / 'assets/kits/models')
    parser.add_argument('--audit', type=Path, help='Optional geometry and hash receipt.')
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    receipt = {}
    with TemporaryDirectory(prefix='compound-grocer-') as tmp:
        folder = Path(tmp)
        surface_maps(folder, 'grocer-pine', (146, 100, 64), 180)
        surface_maps(folder, 'grocer-maple', (188, 155, 112), 200)
        surface_maps(folder, 'grocer-oak', (178, 128, 81), 158)
        surface_maps(folder, 'grocer-liner', (64, 72, 62), 228, weave=True)
        bake_material(folder, 'grocer-spruce', (57, 93, 78), enamel, .13, 173, 0, 16401)
        bake_material(folder, 'grocer-worktop', (209, 210, 186), enamel, .07, 165, 0, 16402)
        for builder, supports, envelope, height in (
            (compact, SALES_SUPPORTS, (.430, .320), 1.165),
            (extended, SALES_SUPPORTS, (.430, .320), 1.165),
            (receiving, RECEIVING_SUPPORTS, (.430, .340), 1.140),
        ):
            model = builder(folder)
            model.write(args.output)
            file = args.output / f'{model.name}.glb'
            receipt[file.name] = audit(file, supports, envelope, height)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(receipt, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()
