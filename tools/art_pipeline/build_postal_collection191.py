"""Build grounded Prairie Post roll cages and the staff-door enamel plate."""

from argparse import ArgumentParser
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_postal185 import BRONZE, CREAM, INK, label, prairie_mark, verify
from build_retail154_sales import front_card
from build_woodworks import axle
from build_workshop157_bench import enamel, finish, mapped


DECKS = (.29, .62, .95)


def finishes(folder):
    finish(folder, "cart-enamel", (63, 113, 111), enamel, .12, 151, 42, 191002)

    plate = Image.new("RGB", (512, 160), INK)
    draw = ImageDraw.Draw(plate)
    draw.rounded_rectangle((8, 8, 503, 151), 12, outline=BRONZE, width=3)
    prairie_mark(draw, (57, 80), 31)
    label(draw, "OUTBOUND MAIL", (297, 59), 40, CREAM)
    label(draw, "PRAIRIE POST", (297, 108), 23, CREAM)
    plate.save(folder / "outbound.png")

    plate = Image.new("RGB", (512, 128), (213, 194, 147))
    draw = ImageDraw.Draw(plate)
    draw.rounded_rectangle((8, 8, 503, 119), 10, outline=INK, width=3)
    label(draw, "STAFF DELIVERY", (256, 64), 44, INK)
    plate.save(folder / "staff-delivery.png")


def cage(folder, standard):
    name = "postal191-collection-standard" if standard else "postal191-collection-compact"
    model = Model(name, folder)
    frame = mapped(model, "Worn blue-green powder-coated frame", "cart-enamel", metallic=1.)
    zinc = model.material("Galvanized welded wire", (.53, .58, .55), .55, .49)
    shelf = model.material("Folded zinc tray", (.35, .41, .39), .65, .57)
    rubber = model.material("Black dock caster rubber", (.036, .043, .042), .86)
    brake = model.material("Safety-yellow toe brake", (.88, .55, .10), .58, .15)
    card = model.material("Outbound identification plate", (1., 1., 1.), .65, base="outbound.png")

    x, z = (.425, .355) if standard else (.380, .302)
    top = 1.54 if standard else 1.42
    for sx in (-1, 1):
        for sz in (-1, 1):
            p, q = sx * x, sz * z
            model.box(frame, (p, (.21 + top) / 2, q), (.033, top - .21, .033))
            axle(model, rubber, (p, .065, q), 0, .045, .065)
            axle(model, zinc, (p, .065, q), 0, .055, .030)
            model.box(zinc, (p, .156, q), (.060, .057, .060))
            if sz == -1:
                model.box(brake, (p, .130, q - .052), (.049, .016, .052))
    for height in (*DECKS, top - .016):
        for p in (-x, x):
            model.box(frame, (p, height - .014, 0.), (.029, .027, 2 * z))
        for q in (-z, z):
            model.box(frame, (0., height - .014, q), (2 * x, .027, .029))
        if height != top - .016:
            model.box(shelf, (0., height - .011, 0.), (2 * x - .030, .022, 2 * z - .030))

    for sign in (-1, 1):
        side = sign * (x - .012)
        for i in range(1, 7):
            at = -z + i * (2 * z / 7.)
            model.box(zinc, (side, (top + .22) / 2, at), (.009, top - .25, .009))
        for i in range(1, 7):
            at = .22 + i * (top - .22) / 7
            model.box(zinc, (side, at, 0.), (.009, .009, 2 * z - .028))
    for i in range(-4, 5):
        model.box(zinc, (i * x / 5, (.22 + top) / 2, z - .012), (.01, top - .25, .01))
    for height in (.38, .57, .76, .95, 1.14, 1.33):
        model.box(zinc, (0., height, z - .012), (2 * x - .030, .009, .009))

    # The upper label and tubular pull bar leave the three tray openings clear.
    model.box(frame, (0., top - .095, -z), (.470, .151, .025))
    front_card(model, card, 0., top - .095, -z - .014, .436, .137)
    rod(model, zinc, (-.275, 1.166, -z - .028), (.275, 1.166, -z - .028), .017, .017)
    for p in (-.275, .275):
        model.box(frame, (p, 1.166, -z + .013), (.040, .045, .090))
    return model


def staff_plate(folder):
    model = Model("postal191-staff-delivery", folder)
    backing = model.material("Dark folded enamel edge", (.06, .105, .10), .58, .24)
    label = model.material("Staff delivery enamel", (1., 1., 1.), .65, base="staff-delivery.png")
    model.box(backing, (0., .057, -.009), (.450, .114, .018))
    front_card(model, label, 0., .057, -.019, .438, .103)
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    parser.add_argument("--audit", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    report = {}
    with TemporaryDirectory(prefix="postal-collection-") as temp:
        folder = Path(temp)
        finishes(folder)
        supports = tuple((0., y, -.04, .45, .35, .22) for y in DECKS)
        for model, limits, contacts in [
            (cage(folder, False), (.415, 1.42, .385), supports),
            (cage(folder, True), (.460, 1.54, .440), supports),
            (staff_plate(folder), (.225, .114, .02), ()),
        ]:
            model.write(args.output)
            path = args.output / f"{model.name}.glb"
            report[path.name] = verify(path, limits, contacts)
    if args.audit:
        args.audit.parent.mkdir(parents=True, exist_ok=True)
        args.audit.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
