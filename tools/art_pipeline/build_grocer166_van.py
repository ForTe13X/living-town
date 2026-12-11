"""Export the compact grocery van, with a bounded docked variant.

The mesh stands at Y=0 and faces local -Z. The open rear cargo mouth
is at +Z. The folded leaves retain the closed van's bay footprint.
"""

from argparse import ArgumentParser
from hashlib import sha256
import json
from math import cos, sin, sqrt, tau
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_grocer164_fixtures import round_corners
from build_retail154_sales import clip, horizontal_area, stream, surface_maps, finish
from build_workshop157_bench import enamel, finish as bake, mapped


AXLE_Y = 0.313
AXLE_X = 0.674
AXLES = (-1.325, 1.286)
ARCH = 0.347
DECK = 0.525
MOUTH = (0.595, 1.675, 2.06)
DECK_WIDTH = 1.180
DECK_START = 0.450
DECK_END = 2.040
SILL_END = 2.100
EPSILON = 0.00003

# Lower coachwork section stations are Z, outer half-width, belt height.
LOWER = [(-2.113, .681, .934), (-1.980, .735, .981), (-1.720, .766, 1.012),
         (-1.277, .793, 1.079), (-.112, .793, 1.079), (1.720, .793, 1.064),
         (1.938, .777, 1.060), (2.062, .738, 1.055)]


def body_section(z):
    for a, b in zip(LOWER, LOWER[1:]):
        if z <= b[0]:
            t = (z - a[0]) / (b[0] - a[0])
            return a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t
    return LOWER[-1][1:]


def casing(model, mat, x, center):
    # The inner bead widens into a rounded tread band. All four tires touch grade.
    edges = ((-.081, .276), (-.070, .301), (-.051, .313), (.051, .313), (.070, .301), (.081, .276))
    for (left, r0), (right, r1) in zip(edges, edges[1:]):
        rod(model, mat, (x + left, AXLE_Y, center), (x + right, AXLE_Y, center), r0, r1, 24)


def ring(model, mat, x, center, inner, outer, side):
    def p(radius, index):
        angle = tau * index / 24
        return (x, AXLE_Y + radius * sin(angle), center + radius * cos(angle))

    for index in range(24):
        face = (p(inner, index), p(outer, index), p(outer, index + 1), p(inner, index + 1))
        model.quad(mat, face if side < 0 else face[::-1])


def wheels(model, m):
    for center in AXLES:
        for side in (-1, 1):
            x = side * AXLE_X
            casing(model, m['tire'], x, center)
            rim = side * (AXLE_X + .082)
            ring(model, m['rubber'], rim, center, .176, .276, side)
            ring(model, m['metal'], rim + side * .005, center, .129, .181, side)
            ring(model, m['rubber'], rim + side * .004, center, .052, .129, side)
            rod(model, m['metal'], (rim, AXLE_Y, center), (rim + side * .014, AXLE_Y, center), .065, .059, 16)
            for i in range(5):
                angle = tau * i / 5
                y, z = AXLE_Y + .092 * sin(angle), center + .092 * cos(angle)
                rod(model, m['metal'], (rim, y, z), (rim + side * .010, y, z), .023, .019, 8)
        rod(model, m['under'], (-AXLE_X, AXLE_Y + .027, center), (AXLE_X, AXLE_Y + .027, center), .044, .044, 10)


def lower_panel(model, m):
    def arch_top(z):
        return max([.403] + [AXLE_Y + sqrt(ARCH * ARCH - (z - a) ** 2)
                            for a in AXLES if abs(z - a) < ARCH])

    edge = sqrt(ARCH * ARCH - (.403 - AXLE_Y) ** 2)
    stations = sorted([row[0] for row in LOWER] + [a + edge * k / 12 for a in AXLES for k in range(-12, 13)])
    for z0, z1 in zip(stations, stations[1:]):
        w0, belt0 = body_section(z0)
        w1, belt1 = body_section(z1)
        for side in (-1, 1):
            low0, low1 = arch_top(z0), arch_top(z1)
            outer0 = (side * (w0 - .020), low0, z0)
            outer1 = (side * (w1 - .020), low1, z1)
            face = (outer1, outer0, (side*w0, belt0, z0), (side*w1, belt1, z1))
            model.quad(m['paint'], face if side > 0 else face[::-1])
            inner0 = (side * (w0 - .087), low0 + .002, z0)
            inner1 = (side * (w1 - .087), low1 + .002, z1)
            sill = (outer0, outer1, inner1, inner0)
            model.quad(m['under'], sill if side > 0 else sill[::-1])
            if low0 > .405 or low1 > .405:
                lip = face[:2] + ((outer0[0] + side*.014, low0+.032, z0),
                                  (outer1[0] + side*.014, low1+.032, z1))
                model.quad(m['rubber'], lip if side > 0 else lip[::-1])

    # Closed rocker bays and a low undertray support the visible wheel recesses.
    model.box(m['under'], (0., .369, .045), (1.104, .104, 3.960))
    for side in (-1, 1):
        model.box(m['rubber'], (side*.773, .516, -.029), (.028, .096, 1.862))
    round_corners(model, m['rubber'], (0., .440, -2.117), (1.391, .185, .126), .046)
    round_corners(model, m['rubber'], (0., .416, 2.116), (1.440, .133, .128), .049)
    model.box(m['paint'], (0., .698, -2.071), (1.350, .340, .102))


def side(model, mat, shape, sign):
    face = tuple((sign * x, y, z) for x, y, z in shape)
    model.quad(mat, (face[1], face[0], face[3], face[2]) if sign > 0 else face)


def cab(model, m):
    hood = [(-2.113, .681, .934), (-1.965, .739, 1.010), (-1.515, .774, 1.053), (-1.277, .793, 1.079)]
    for (z0, x0, y0), (z1, x1, y1) in zip(hood, hood[1:]):
        model.quad(m['cream'], ((-x0, y0, z0), (-x1, y1, z1), (x1, y1, z1), (x0, y0, z0)))
    for x in (-.376, .376):
        model.quad(m['metal'], ((x-.006, 1.018, -1.892), (x-.006, 1.069, -1.371),
                                (x+.006, 1.069, -1.371), (x+.006, 1.018, -1.892)))

    outer = [(-.793, 1.079, -1.277), (.793, 1.079, -1.277),
             (.679, 1.713, -.766), (-.679, 1.713, -.766)]
    glass = [(-.709, 1.133, -1.233), (.709, 1.133, -1.233),
             (.621, 1.666, -.803), (-.621, 1.666, -.803)]
    for i in range(4):
        n = (i + 1) % 4
        model.quad(m['paint'], (outer[n], outer[i], glass[i], glass[n]))
    model.quad(m['glass'], glass[::-1])
    for x in (-.365, .365):
        rod(model, m['rubber'], (x+.171, 1.141, -1.233), (x-.112, 1.218, -1.174), .013, .012, 6)

    for sign in (-1, 1):
        outer = [(.793, 1.079, -1.277), (.793, 1.079, -.112),
                 (.679, 1.713, -.112), (.679, 1.713, -.766)]
        glass = [(.783, 1.122, -1.171), (.783, 1.122, -.187),
                 (.693, 1.648, -.187), (.693, 1.648, -.758)]
        for i in range(4):
            n = (i + 1) % 4
            side(model, m['paint'], (outer[i], outer[n], glass[n], glass[i]), sign)
        side(model, m['glass'], glass, sign)
        side(model, m['rubber'], [(.788, 1.120, -.975), (.785, 1.120, -.950),
                                  (.687, 1.650, -.718), (.689, 1.650, -.744)], sign)
        model.box(m['under'], (sign*.792, 1.165, -1.049), (.049, .046, .079))
        round_corners(model, m['rubber'], (sign*.822, 1.218, -1.058), (.068, .102, .168), .019)
        model.box(m['mirror'], (sign*.825, 1.221, -.976), (.058, .068, .005))
        model.box(m['rubber'], (sign*.783, .902, -.250), (.029, .029, .146))
        model.box(m['metal'], (sign*.797, .905, -.247), (.011, .014, .091))

    # Interior geometry remains visible through tinted glazing.
    round_corners(model, m['under'], (0., .882, -1.095), (1.357, .232, .311), .063)
    model.box(m['under'], (0., .518, -.724), (1.333, .054, 1.167))
    for x in (-.350, .350):
        round_corners(model, m['fabric'], (x, .641, -.648), (.421, .150, .455), .054)
        round_corners(model, m['fabric'], (x, .928, -.409), (.420, .579, .142), .039)
        round_corners(model, m['fabric'], (x, 1.264, -.410), (.241, .142, .091), .022)
    for i in range(16):
        def spoke(j):
            a = tau * j / 16
            return (-.345 + .154*cos(a), 1.085 + .154*sin(a), -.879 + .067*sin(a))
        rod(model, m['rubber'], spoke(i), spoke(i+1), .014, .014, 6)


def cargo_body(model, m):
    sections = [(-.766, .679, 1.713, 1.790), (-.555, .687, 1.742, 1.824),
                (-.112, .688, 1.744, 1.835), (.480, .688, 1.744, 1.839),
                (1.795, .681, 1.736, 1.838), (2.062, .650, 1.700, 1.776)]
    for (z0, x0, edge0, crown0), (z1, x1, edge1, crown1) in zip(sections, sections[1:]):
        roof0 = [(-x0, edge0, z0), (-x0+.093, crown0, z0), (x0-.093, crown0, z0), (x0, edge0, z0)]
        roof1 = [(-x1, edge1, z1), (-x1+.093, crown1, z1), (x1-.093, crown1, z1), (x1, edge1, z1)]
        for k in range(3):
            model.quad(m['cream'], (roof0[k], roof1[k], roof1[k+1], roof0[k+1]))
        if z0 >= -.112:
            w0, y0 = body_section(z0)
            w1, y1 = body_section(z1)
            for sign in (-1, 1):
                side(model, m['paint'], [(w0, y0, z0), (w1, y1, z1),
                                         (x1, edge1, z1), (x0, edge0, z0)], sign)
    for x in (-.446, -.188, .188, .446):
        round_corners(model, m['cream'], (x, 1.841, .827), (.025, .016, 1.738), .009)

    for sign in (-1, 1):
        # The livery lies flush on the shallow side panel between curb door seams.
        def badge(y, z):
            return (.793 - (.793-.688)*(y-1.073)/.671 + .003, y, z)
        side(model, m['livery'], (badge(1.261, .365), badge(1.261, 1.524),
                                 badge(1.576, 1.524), badge(1.576, .365)), sign)
        model.box(m['rubber'], (sign*.788, 1.082, .712), (.026, .024, 1.591))
        model.box(m['metal'], (sign*.797, 1.085, .694), (.012, .006, 1.338))
        model.box(m['under'], (sign*.802, 1.051, .043), (.023, .035, .147))
        model.box(m['metal'], (sign*.813, 1.054, .043), (.012, .013, .097))
        model.box(m['amber'], (sign*.767, .739, 1.831), (.044, .050, .146))
        model.box(m['amber'], (sign*.748, .703, -1.889), (.041, .056, .127))


def front_fittings(model, m):
    model.box(m['under'], (0., .747, -2.124), (.580, .201, .023))
    for y in (.684, .725, .766, .807):
        model.box(m['metal'], (0., y, -2.142), (.505, .013, .024))
    for x in (-.554, .554):
        model.box(m['under'], (x, .802, -2.117), (.254, .166, .037))
        model.box(m['lamp'], (x, .815, -2.139), (.226, .097, .022))
        model.box(m['amber'], (x, .754, -2.138), (.219, .032, .018))
        model.box(m['metal'], (x, .427, -2.172), (.087, .033, .013))
    model.box(m['tag'], (0., .438, -2.175), (.258, .087, .008))


def cargo_hold(model, m):
    model.box(m['deck'], (0., DECK-.018, .932), (1.386, .036, 2.216))
    model.box(m['metal'], (0., DECK-.018, (DECK_END+SILL_END)/2),
              (1.216, .036, SILL_END-DECK_END))
    model.box(m['under'], (0., 1.086, -.173), (1.338, 1.092, .056))
    for sign in (-1, 1):
        model.box(m['liner'], (sign*.711, .865, 1.029), (.029, .680, 2.006))
        model.box(m['liner'], (sign*.675, 1.452, 1.006), (.028, .521, 2.065))
        model.box(m['metal'], (sign*.678, .772, 1.015), (.029, .044, 1.935))
        round_corners(model, m['rubber'], (sign*.682, .580, AXLES[1]), (.166, .170, .591), .029)
        for z in (.661, 1.792):
            model.box(m['under'], (sign*.651, .790, z), (.042, .099, .062))
        # Reflectors and studs live outside the clear rear aperture.
        model.box(m['paint'], (sign*.673, 1.114, 2.029), (.151, 1.183, .116))
        model.box(m['rubber'], (sign*.602, 1.115, 2.088), (.014, 1.160, .020))
        model.box(m['under'], (sign*.680, 1.078, 2.097), (.102, .413, .016))
        model.box(m['red'], (sign*.680, 1.182, 2.109), (.086, .165, .022))
        model.box(m['amber'], (sign*.680, 1.072, 2.109), (.084, .047, .022))
        model.box(m['lamp'], (sign*.680, .993, 2.110), (.084, .080, .022))
        model.box(m['red'], (sign*.527, .425, 2.170), (.119, .032, .014))
    model.box(m['cream'], (0., 1.723, 2.038), (1.302, .096, .090))
    model.box(m['red'], (0., 1.720, 2.090), (.335, .025, .015))
    model.box(m['liner'], (0., 1.700, 1.060), (1.341, .040, 2.031))
    model.box(m['lamp'], (0., 1.669, 1.841), (.362, .024, .085))


def leaves(model, m, opened):
    for sign in (-1, 1):
        def part(mat, u, y, v, width, height, depth):
            if opened:
                model.box(mat, (sign*(.839-v), y, 2.063-u), (depth, height, width))
            else:
                model.box(mat, (sign*(.688-u), y, 2.063+v), (width, height, depth))

        part(m['paint'], .337, .860, .010, .656, .648, .038)
        part(m['paint'], .337, 1.635, .010, .656, .083, .038)
        for u in (.049, .625):
            part(m['paint'], u, 1.388, .010, .080, .410, .038)
        part(m['glass'], .339, 1.390, .012, .502, .407, .014)
        part(m['liner'], .337, .856, -.009, .556, .505, .015)
        part(m['rubber'], .570, 1.083, -.007, .092, .042, .015)
        if not opened:
            part(m['tag'], .367, .850, .035, .274, .094, .010)
            part(m['under'], .583, 1.114, .035, .098, .038, .016)
        for height in (.681, 1.535):
            x = sign*(.825 if opened else .728)
            model.box(m['metal'], (x, height, 2.077), (.051, .076, .046))
            rod(model, m['under'], (x, height-.040, 2.105), (x, height+.042, 2.105), .019, .019, 10)


def van(folder, opened):
    state = 'open' if opened else 'closed'
    model = Model(f'grocer166-van-{state}', folder)
    m = {
        'paint': mapped(model, 'Satin fern vehicle enamel', 'van-fern', metallic=1.),
        'cream': mapped(model, 'Warm ivory enamel', 'van-cream', metallic=1.),
        'tire': model.material('Charcoal tire rubber', (.033, .039, .037), .76),
        'rubber': model.material('Bumper and wheel-well polymer', (.057, .065, .062), .68),
        'under': model.material('Chassis and molded dashboard', (.081, .093, .085), .77),
        'metal': model.material('Brushed zinc and wheel rims', (.570, .599, .560), .36, .68),
        'fabric': finish(model, 'Woven cab seats', 'van-seat'),
        'liner': finish(model, 'Washable sealed birch liner', 'van-birch'),
        'deck': finish(model, 'Textured washable load floor', 'van-deck'),
        'glass': model.material('Smoked safety glass', (.071, .144, .175), .26, .13),
        'mirror': model.material('Rearview mirror glass', (.386, .497, .519), .14, .82),
        'red': model.material('Ruby tail lenses', (.490, .025, .009), .30),
        'amber': model.material('Amber signal lenses', (.730, .302, .035), .38),
        'lamp': model.material('Clear opal lighting lenses', (.824, .806, .659), .24, .16),
        'tag': model.material('Ivory fleet plates', (.698, .691, .537), .52),
        'livery': model.material('Original co-op produce livery', (1., 1., 1.), .62, base='van-livery.png'),
    }
    glass = model.materials[m['glass']]
    glass['alphaMode'] = 'BLEND'
    glass['pbrMetallicRoughness']['baseColorFactor'][3] = .62
    model.materials[m['lamp']]['emissiveFactor'] = [.14, .14, .10]
    model.materials[m['red']]['emissiveFactor'] = [.08, .005, .004]
    lower_panel(model, m)
    wheels(model, m)
    cab(model, m)
    cargo_body(model, m)
    front_fittings(model, m)
    cargo_hold(model, m)
    leaves(model, m, opened)
    return model


def textures(folder):
    bake(folder, 'van-fern', (66, 105, 89), enamel, .09, 134, 35, 16601)
    bake(folder, 'van-cream', (209, 200, 174), enamel, .07, 131, 28, 16602)
    surface_maps(folder, 'van-birch', (159, 133, 91), 187)
    surface_maps(folder, 'van-seat', (73, 91, 87), 227, weave=True)
    surface_maps(folder, 'van-deck', (63, 72, 68), 233, weave=True)
    card = Image.new('RGB', (512, 146), (219, 211, 178))
    draw = ImageDraw.Draw(card)
    draw.rounded_rectangle((8, 8, 503, 137), radius=13, outline=(45, 83, 69), width=5)
    draw.ellipse((38, 33, 111, 109), fill=(54, 89, 74))
    draw.arc((53, 47, 93, 91), 205, 537, fill=(230, 215, 167), width=6)
    draw.line((73, 82, 88, 48), fill=(230, 215, 167), width=5)
    draw.text((298, 74), 'CO-OP PRODUCE', anchor='mm', font=ImageFont.load_default(size=38), fill=(40, 65, 53))
    card.save(folder / 'van-livery.png')


def box_clip(face, limits):
    for axis, low, high in limits:
        face = clip(face, axis, low, high)
    return face


def audit(path, opened):
    data = path.read_bytes()
    assert unpack_from('<4sII', data) == (b'glTF', 2, len(data))
    size, tag = unpack_from('<I4s', data, 12)
    assert tag == b'JSON'
    doc = json.loads(data[20:20+size])
    assert len(doc['meshes']) == 1 and all('uri' not in image for image in doc['images'])
    points, faces = [], []
    payload = data[28+size:]
    for primitive in doc['meshes'][0]['primitives']:
        vertices = stream(doc, payload, primitive['attributes']['POSITION'], '<3f')
        indices = [i for (i,) in stream(doc, payload, primitive['indices'], '<H')]
        points.extend(vertices)
        faces.extend([vertices[i] for i in indices[n:n+3]] for n in range(0, len(indices), 3))
    axes = tuple(zip(*points))
    low, high = list(map(min, axes)), list(map(max, axes))
    assert abs(low[1]) < EPSILON and high[1] <= 1.850 + EPSILON, (path.name, low, high)
    assert max(abs(low[0]), abs(high[0])) <= .856 + EPSILON, (path.name, low, high)
    assert max(abs(low[2]), abs(high[2])) <= 2.180 + EPSILON, (path.name, low, high)
    assert len(faces) < 7800, (path.name, len(faces))
    deck = ((0, -DECK_WIDTH/2, DECK_WIDTH/2), (2, DECK_START, DECK_END))
    area = sum(horizontal_area(box_clip(face, deck)) for face in faces
               if all(abs(p[1]-DECK) < EPSILON for p in face))
    assert abs(area-DECK_WIDTH*(DECK_END-DECK_START)) < EPSILON, (path.name, area)
    clear = ((0, -DECK_WIDTH/2+EPSILON, DECK_WIDTH/2-EPSILON),
             (1, DECK+EPSILON, DECK+.45), (2, DECK_START, DECK_END-EPSILON))
    assert not any(box_clip(face, clear) for face in faces), f'Blocked load floor: {path.name}'
    if opened:
        width, top, z = MOUTH
        aperture = ((0, -width+EPSILON, width-EPSILON), (1, DECK+EPSILON, top-EPSILON), (2, z, 2.18))
        assert not any(box_clip(face, aperture) for face in faces), f'Blocked cargo mouth: {path.name}'
    return dict(triangles=len(faces), bounds_min_m=[round(a, 6) for a in low],
                bounds_max_m=[round(a, 6) for a in high], axle_centres_m=[[AXLE_X, AXLE_Y, z] for z in AXLES],
                cargo_deck_y_m=DECK, deck_area_m2=round(area, 6), loading_width_m=DECK_WIDTH,
                sill_z_m=SILL_END, open=opened, embedded_images=len(doc['images']),
                sha256=sha256(data).hexdigest())


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT / 'assets/kits/models')
    parser.add_argument('--audit', type=Path, help='Optional geometry and SHA-256 receipt.')
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    receipt = {}
    with TemporaryDirectory(prefix='grocer166-van-') as temp:
        folder = Path(temp)
        textures(folder)
        for opened in (False, True):
            model = van(folder, opened)
            model.write(args.output)
            file = args.output / f'{model.name}.glb'
            receipt[file.name] = audit(file, opened)
    if args.audit:
        args.audit.parent.mkdir(exist_ok=True, parents=True)
        args.audit.write_text(json.dumps(receipt, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()
