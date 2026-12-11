"""Build original produce receiving equipment and empty cart cargo.

All parts face local -Z and set their feet on Y=0. The three equipment decks
carry stock at Y=.85 over X [-.35, .35] and Z [-.295, .035]. A crate stands on
the handcart's toe plate at (0, .080, -.182). Its stacking pitch is .246 m.
"""

from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_market161_stalls import plate, worktop
from build_retail154_sales import front_card
from build_workshop157_bench import enamel, finish, mapped


def stainless(x, y):
    grooves = .18 * sin(y * 1.8 + sin(x * .055) * .09)
    brush = .25 * sin(y * .62 + x * .013)
    scratches = .12 * sin((y + .027 * x) * 2.4) * (cos(x * .063 + y * .11) ** 4)
    return grooves + brush + scratches


def galvanized(x, y):
    spangle = cos(.25 * x + .23 * y) * sin(.11 * x - .37 * y)
    finer = .38 * sin(.64 * x + .40 * y) * cos(.42 * x - .27 * y)
    return .40 * spangle + finer


def molded(x, y):
    stipple = .26 * sin(x * 1.56 + y * 1.12) * cos(y * 1.68 - x * .42)
    wear = .38 * abs(sin(y * .037 + .26 * cos(x * .115))) ** 7
    return stipple + wear + .09 * sin(y * .16 + x * .09)


def bake(folder):
    for name, color, texture, relief, roughness, metallic, seed in [
        ("brushed", (172, 180, 177), stainless, .19, 110, 166, 16221),
        ("zinc", (152, 162, 155), galvanized, .23, 142, 143, 16222),
        ("dark-bench", (68, 88, 87), molded, .16, 191, 0, 16223),
        ("cool-panel", (180, 200, 195), enamel, .13, 155, 0, 16224),
        ("cart-red", (170, 76, 38), enamel, .24, 159, 0, 16225),
        ("crate-green", (65, 119, 86), molded, .23, 174, 0, 16226),
    ]:
        finish(folder, name, color, texture, relief, roughness, metallic, seed)


def chrome(model):
    return mapped(model, "Directional brushed stainless", "brushed", metallic=1.)


def zinc(model):
    return mapped(model, "Spangled galvanized steel", "zinc", metallic=1.)


def foot_pads(model):
    return model.material("Scuffed hard rubber pads", (.075, .079, .073), .90)


def open_frame(model, posts, feet, *, leg=.05):
    for x in (-.382, .382):
        for z in (-.282, .269):
            model.box(feet, (x, .013, z), (.091, .026, .083))
            model.box(posts, (x, .416, z), (leg, .785, leg))
            model.box(posts, (x, .056, z), (.072, .034, .069))
        model.box(posts, (x, .222, -.007), (leg, .039, .555))
        model.box(posts, (x, .763, -.007), (.047, .060, .598))
    for z in (-.277, .270):
        model.box(posts, (0., .758, z), (.756, .047, .038))
    model.box(posts, (0., .225, .269), (.758, .048, .042))


def tag(model, folder, word, y, z, width, tone, ink):
    painted = plate(model, folder, word, tone, ink)
    body = model.material(f"{word.title()} plate edge", (.23, .25, .22), .61, .16)
    model.box(body, (0., y, z), (width + .011, .085, .014))
    front_card(model, painted, 0., y, z - .009, width, .075)


def receiving(folder):
    model = Model("market162-receiving", folder)
    steel = zinc(model)
    roller = chrome(model)
    work = mapped(model, "Non-slip polymer receiver", "dark-bench", metallic=0.)
    foot = foot_pads(model)
    paint = model.material("Dock yellow edge guards", (.59, .37, .085), .62, .06)
    ink = model.material("Checker's slate", (.055, .101, .119), .68)
    open_frame(model, steel, foot, leg=.061)
    worktop(model, work)
    model.box(steel, (0., .779, -.312), (.837, .055, .058))
    tag(model, folder, "RECEIVING", .725, -.339, .440, (49, 76, 76), (238, 225, 171))
    for x in (-.421, .421):
        model.box(paint, (x, .887, .203), (.052, .084, .306))
        model.box(steel, (x, .772, .203), (.062, .041, .318))
        model.box(paint, (x, .813, -.339), (.066, .047, .070))
    for z in (.087, .135, .183, .231, .279, .327):
        # The low conveyor is behind the flat transfer surface.
        rod(model, roller, (-.389, .859, z), (.389, .859, z), .018, .018, 12)
    for x in (-.358, .358):
        model.box(steel, (x, .949, .305), (.036, .177, .041))
        model.box(ink, (x, 1.039, .305), (.049, .018, .052))
    model.box(steel, (0., .985, .318), (.705, .044, .031))
    model.box(steel, (0., .216, -.020), (.735, .035, .459))
    return model


def sorting(folder):
    model = Model("market162-sorting", folder)
    top = chrome(model)
    foot = foot_pads(model)
    zinc_frame = zinc(model)
    recessed = model.material("Shadow under wash grate", (.099, .124, .120), .48, .33)
    dark = model.material("Sealed dark scale body", (.099, .127, .153), .66, .03)
    lcd = model.material("Low-glare scale window", (.135, .215, .175), .27, .08)
    keypad = model.material("Warm membrane keys", (.63, .56, .37), .73)
    open_frame(model, zinc_frame, foot)
    worktop(model, top)
    model.box(top, (0., .787, -.319), (.846, .075, .043))
    tag(model, folder, "SORT & WEIGH", .708, -.333, .458, (55, 70, 78), (231, 233, 210))
    model.box(recessed, (-.181, .851, .188), (.431, .014, .241))
    for z in (.086, .123, .160, .197, .234, .271, .307):
        model.box(top, (-.181, .866, z), (.434, .016, .016))
    for x in (-.409, .047):
        model.box(top, (x, .875, .195), (.023, .037, .236))
    # Platform, pedestal and inset controls stand behind the stock rectangle.
    model.box(dark, (.222, .877, .230), (.304, .054, .202))
    model.box(top, (.222, .923, .204), (.295, .031, .190))
    model.box(zinc_frame, (.259, 1.008, .320), (.034, .219, .048))
    model.box(dark, (.259, 1.113, .303), (.226, .097, .075))
    model.box(lcd, (.232, 1.123, .262), (.126, .043, .009))
    for x in (.302, .324, .346):
        model.box(keypad, (x, 1.096, .261), (.014, .016, .012))
    for x in (-.320, .320):
        for y in (.255, .298):
            model.box(top, (x, y, -.016), (.051, .027, .490))
    model.box(zinc_frame, (0., .278, .064), (.626, .034, .330))
    return model


def cold_shelf(folder):
    model = Model("market162-cold-shelf", folder)
    galvanized_frame = zinc(model)
    top = chrome(model)
    enamel_panel = mapped(model, "Pale washable cold-room enamel", "cool-panel", metallic=0.)
    foot = foot_pads(model)
    vent = model.material("Open mesh grille recesses", (.108, .151, .149), .71, .10)
    blue = model.material("Blue insulated edge cover", (.219, .334, .365), .72, .02)
    open_frame(model, galvanized_frame, foot, leg=.057)
    worktop(model, top)
    for x in (-.396, .396):
        model.box(galvanized_frame, (x, 1.021, .285), (.048, .414, .062))
        for y in (.439, .604, .729):
            model.box(vent, (x, y, -.289), (.015, .020, .004))
    model.box(enamel_panel, (0., 1.031, .296), (.737, .353, .045))
    model.box(top, (0., 1.218, .285), (.831, .034, .067))
    model.box(blue, (0., .898, .257), (.729, .077, .038))
    for x in (-.309, -.281, -.253, -.225, -.197, -.169, .169, .197, .225, .253, .281, .309):
        model.box(vent, (x, 1.038, .271), (.016, .117, .011))
    tag(model, folder, "COLD HOLD", 1.038, .256, .295, (60, 93, 104), (228, 234, 224))
    for y in (.244, .492):
        for z in (-.281, .255):
            model.box(galvanized_frame, (0., y - .018, z), (.774, .046, .031))
        for x in (-.330, -.220, -.110, 0., .110, .220, .330):
            model.box(top, (x, y + .006, -.009), (.030, .022, .541))
    return model


def wheel(model, tire, metal, hub, x):
    center_y, center_z = .112, .149
    radius = .112
    stations = [(-.031, .098), (-.022, radius), (.022, radius), (.031, .098)]
    for (left, edge1), (right, edge2) in zip(stations, stations[1:]):
        rod(model, tire, (x + left, center_y, center_z), (x + right, center_y, center_z), edge1, edge2, 24)
    for side in (-1, 1):
        def point(r, index):
            angle = 2 * pi * index / 24
            return (x + .032 * side, center_y + r * sin(angle), center_z + r * cos(angle))

        for index in range(24):
            for inner, outer, mat in ((.054, .099, tire), (.024, .054, metal), (.002, .024, hub)):
                corners = [point(inner, index), point(outer, index), point(outer, index + 1), point(inner, index + 1)]
                model.quad(mat, corners if side == -1 else corners[::-1])


def handcart(folder):
    model = Model("market162-handcart", folder)
    frame = mapped(model, "Oxide enamel tubular frame", "cart-red", metallic=0.)
    deck = zinc(model)
    hardware = chrome(model)
    rubber = foot_pads(model)
    hub = model.material("Black cart hub", (.119, .130, .120), .59, .19)
    for x in (-.219, .219):
        rod(model, frame, (x, .081, .051), (x, 1.059, .139), .025, .022, 10)
        rod(model, frame, (x, 1.055, .137), (x, 1.087, .190), .022, .022, 10)
        model.box(hardware, (x, .168, .112), (.071, .118, .079))
        model.box(rubber, (x, .016, -.316), (.070, .032, .072))
    for y, z in ((.414, .072), (.656, .091), (.872, .121)):
        rod(model, frame, (-.213, y, z), (.213, y, z), .017, .017, 10)
        model.box(deck, (0., y, z - .020), (.330, .049, .017))
    for a, b in [((-.221, 1.084, .190), (.221, 1.084, .190)),
                 ((-.222, .107, .150), (.222, .107, .150))]:
        rod(model, frame, a, b, .022, .022, 12)
    rod(model, rubber, (-.135, 1.084, .190), (.135, 1.084, .190), .028, .028, 12)
    model.box(deck, (0., .062, -.182), (.545, .036, .396))
    model.box(frame, (0., .040, -.166), (.482, .015, .366))
    for x in (-.259, .259):
        model.box(frame, (x, .107, -.176), (.023, .054, .372))
    for x in (-.279, .279):
        wheel(model, rubber, hardware, hub, x)
    return model


def produce_crate(folder):
    model = Model("market162-produce-crate", folder)
    plastic = mapped(model, "Scuffed orchard crate HDPE", "crate-green", metallic=0.)
    protected = model.material("Interior crate reinforcement", (.106, .205, .150), .73)
    label = plate(model, folder, "ORCHARD", (36, 78, 56), (226, 224, 177))
    for x in (-.222, .222):
        for z in (-.156, .156):
            model.box(protected, (x, .013, z), (.045, .026, .042))
            model.box(plastic, (x, .122, z), (.047, .201, .048))
    model.box(protected, (0., .033, 0.), (.460, .026, .312))
    # Open vent rows and side handles expose the stack's real empty volume.
    for z in (-.169, .169):
        for y in (.053, .124, .227):
            model.box(plastic, (0., y, z), (.492, .035, .024))
        for x in (-.163, -.122, -.081, .081, .122, .163):
            model.box(plastic, (x, .139, z), (.021, .155, .016))
        for x in (-.058, .058):
            model.box(protected, (x, .093, z), (.018, .081, .020))
    for x in (-.234, .234):
        for y in (.054, .121, .227):
            model.box(plastic, (x, y, 0.), (.025, .037, .326))
        for z in (-.123, -.081, .081, .123):
            model.box(plastic, (x, .140, z), (.021, .158, .021))
    model.box(plastic, (0., .154, -.178), (.128, .060, .016))
    front_card(model, label, 0., .154, -.187, .121, .041)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    destination = parser.parse_args().output
    destination.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="market-receiving-") as temporary:
        folder = Path(temporary)
        bake(folder)
        for fixture in (receiving, sorting, cold_shelf, handcart, produce_crate):
            fixture(folder).write(destination)


if __name__ == "__main__":
    main()
