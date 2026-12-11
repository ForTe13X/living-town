"""Build two original farm fixtures with a shared, usable live-stock worktop."""

from argparse import ArgumentParser
from itertools import pairwise
from math import cos, sin, sqrt
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_court_props import Model, ROOT
from build_gallery_fittings import rod
from build_kitchen_wall_run import sink_bowl, slab
from build_living128_decor import substrate
from build_parlor_seating import circle_part


# Front is local -Z. Live stock uses X [-.265, .265] and Z [-.236, .084].
WORKTOP = .900


def surface_maps(folder, name, timber):
    """Bake anisotropic tool marks or grained boards into a coherent PBR set."""
    width, height = 320, 192
    palette = (152, 105, 60) if timber else (166, 176, 172)
    rng = Random(13045 if timber else 13025)
    raised, diffuse, orm = [], [], []
    for y in range(height):
        row = []
        board, lateral = divmod(y, 48)
        joint = max(0, 1 - min(lateral, 47 - lateral) / 2)
        shift = sin(y / 53) + cos(y / 32)
        for x in range(width):
            fibre = rng.uniform(-1.0, 1.0)
            if timber:
                knot = 3.8 * sin(x / 68 + board * 2)
                mark = sin(lateral * .84 + knot) + .46 * sin(lateral * 2.56 + x * .067)
                tone = board * 2 - 3 + 8 * mark + 2.8 * fibre - 15 * joint
                height_sample = .22 - .051 * joint + .010 * mark + .004 * fibre
                roughness = 162 + 9 * mark + 10 * joint
            else:
                mark = .54 * sin(y * 1.96 + shift) + .27 * cos(y * 2.98 + x / 23)
                abrasion = sin(x / 19 + shift) * sin(y / 31)
                tone = 8 * mark + 2.5 * abrasion + 2.1 * fibre
                height_sample = .23 + .014 * mark + .005 * abrasion + .002 * fibre
                roughness = 93 + 9 * mark + 12 * abrasion
            diffuse.append(tuple(round(c + tone) for c in palette))
            orm.append((round(251 - 22 * joint) if timber else 253,
                        round(roughness), 0 if timber else 177))
            row.append(height_sample)
        raised.append(row)
    normal = []
    for y in range(height):
        for x in range(width):
            dx = raised[y][(x - 1) % width] - raised[y][(x + 1) % width]
            dy = raised[(y + 1) % height][x] - raised[(y - 1) % height][x]
            length = sqrt(1 + dx * dx + dy * dy)
            normal.append(tuple(round(127.5 + 127.5 * value / length) for value in (dx, dy, 1)))
    for channel, pixels in [("diffuse", diffuse), ("normal", normal), ("orm", orm)]:
        image = Image.new("RGB", (width, height))
        image.putdata(pixels)
        image.save(folder / f"{name}-{channel}.png", optimize=True)


def finish_maps(folder):
    surface_maps(folder, "planed-oak", timber=True)
    surface_maps(folder, "washed-zinc", timber=False)
    for name, palette, seed in [
        ("blue-enamel", (85, 125, 136), 647),
        ("iron-oxide", (131, 72, 53), 993),
        ("end-grain", (123, 86, 51), 541),
    ]:
        grain = substrate(
            (224, 112), palette, seed,
            lambda x, y: 3.9 * sin(y / 8 + cos(x / 32)) + 1.1 * sin(y * 2.3),
        )
        grain.save(folder / f"{name}.jpg", quality=92, subsampling=0)


def worktop(model, name):
    return model.material(name, (1, 1, 1), 1.0, 1.0, base=f"{name}-diffuse.png",
                          normal=f"{name}-normal.png", arm=f"{name}-orm.png")


def paint(model, name):
    return model.material(name, (1, 1, 1), .62, .19, base=f"{name}.jpg")


def hose_bib(model, metal, valve, rubber, x, z):
    circle_part(model, metal, (x, .899, z), [
        (0, .024, .024), (.011, .023, .023), (.064, .009, .009),
    ], 12)
    for a, b in pairwise([
        (x, .961, z), (x, .963, z - .036), (x, .950, z - .052),
        (x, .942, z - .052),
    ]):
        rod(model, metal, a, b, .010, .010, 10)
    rod(model, valve, (x - .024, .957, z), (x + .024, .957, z), .009, .009, 8)
    circle_part(model, rubber, (x, .935, z - .052),
                [(0, .010, .010), (.008, .010, .010)], 12)


def wash_bench(folder):
    model = Model("farm130-wash-bench", folder)
    zinc = worktop(model, "washed-zinc")
    blue = paint(model, "blue-enamel")
    bright = model.material("Rounded steel edges", (.61, .66, .65), .40, .55)
    dark = model.material("Wet recess and rubber", (.095, .128, .132), .79)
    brass = model.material("Weathered brass hose valve", (.54, .34, .12), .55, .57)
    for x in (-.398, .398):
        for z in (-.260, .264):
            circle_part(model, dark, (x, 0, z),
                        [(0, .045, .045), (.018, .043, .043), (.035, .032, .032)], 12)
            rod(model, blue, (x, .032, z), (x, .852, z), .028, .033, 12)
        rod(model, bright, (x, .231, -.260), (x, .231, .269), .017, .017, 10)
    rod(model, blue, (-.397, .267, .263), (.397, .267, .263), .019, .019, 10)
    for sign in (-1, 1):
        rod(model, bright, (sign * .386, .278, .251),
            (-sign * .386, .768, .251), .011, .011, 8)
    model.box(blue, (0, .803, -.299), (.893, .113, .067))
    model.box(bright, (0, .862, -.326), (.919, .031, .033))

    # The coplanar front deck carries live goods. The actual trough starts beyond it.
    slab(model, zinc, -.458, .458, -.349, .118, .872, WORKTOP)
    slab(model, zinc, -.458, -.377, .118, .349, .872, WORKTOP)
    slab(model, zinc, .366, .458, .118, .349, .872, WORKTOP)
    slab(model, zinc, -.377, .366, .293, .349, .872, WORKTOP)
    sink_bowl(model, zinc, (-.336, .325, .156, .261, .816),
              (-.377, .366, .118, .293, WORKTOP))
    model.box(bright, (0, .914, .336), (.908, .037, .024))
    for i in range(11):
        x = -.247 + i * .044
        rod(model, bright, (x, .887, .139), (x, .887, .265), .006, .006, 8)
    circle_part(model, dark, (-.283, .817, .212), [(0, .023, .023), (.004, .023, .023)], 16)
    for x in (-.290, -.276):
        rod(model, bright, (x, .821, .200), (x, .821, .224), .0018, .0018, 8)
    # Jog behind the transverse brace to put the outlet above the court grate.
    for a, b in pairwise([
        (-.283, .817, .212), (-.283, .747, .212), (-.283, .645, .267),
        (-.283, .574, .267), (-.283, .506, .311), (-.283, .043, .311),
    ]):
        rod(model, dark, a, b, .019, .019, 12)
    for y in (.495, .053):
        circle_part(model, bright, (-.283, y, .311),
                    [(0, .023, .023), (.012, .023, .023)], 12)
    hose_bib(model, bright, brass, dark, .312, .308)
    return model


def utility_table(folder):
    model = Model("farm130-utility-table", folder)
    oak = worktop(model, "planed-oak")
    timber = paint(model, "end-grain")
    oxide = paint(model, "iron-oxide")
    iron = model.material("Oiled tool steel", (.18, .195, .166), .66, .42)
    rubber = model.material("Ribbed dry feet", (.084, .087, .070), .86)
    for x in (-.397, .397):
        for z in (-.266, .266):
            model.box(rubber, (x, .014, z), (.080, .028, .076))
            model.box(timber, (x, .444, z), (.074, .832, .074))
            model.box(oxide, (x, .725, z), (.087, .160, .087))
        for z in (-.142, .142):
            model.box(iron, (x, .728, z), (.056, .035, .137))
    for z in (-.262, .262):
        model.box(timber, (0, .202, z), (.830, .089, .075))
        model.box(oxide, (0, .792, z), (.853, .110, .079))
    for i in range(6):
        model.box(timber, (-.332 + i * .133, .246, 0), (.114, .024, .515))
    for sign in (-1, 1):
        rod(model, iron, (sign * .373, .275, .245),
            (-sign * .373, .739, .245), .010, .010, 8)

    slab(model, oak, -.465, .465, -.351, .351, .858, WORKTOP)
    for x in (-.409, .409):
        # A riveted square corner protects the main slab without protruding into stock.
        model.box(iron, (x, .898, -.306), (.086, .006, .087))
        for z in (-.288, -.329):
            circle_part(model, oxide, (x, .901, z), [(0, .005, .005), (.004, .005, .005)], 8)
    model.box(oxide, (0, .939, .303), (.824, .078, .035))
    # Technically part of the bench, this hook strip takes away no display surface.
    for x in (-.305, -.183, -.061, .061, .183, .305):
        rod(model, iron, (x, .955, .291), (x, .955, .204), .008, .008, 8)
        rod(model, iron, (x, .955, .204), (x, .977, .204), .008, .008, 8)
    for x in (-.366, .366):
        model.box(iron, (x, .925, .267), (.042, .049, .049))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="farm-work-court-maps-") as temp:
        folder = Path(temp)
        finish_maps(folder)
        for build in (wash_bench, utility_table):
            build(folder).write(output)


if __name__ == "__main__":
    main()
