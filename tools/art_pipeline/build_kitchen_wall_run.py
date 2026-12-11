"""Build original one-metre fitted kitchen units and a shallow wall cupboard.

The tile centre on the floor is the origin. Y is up and the working face is -Z.
Floor units share the full-width worktop and backsplash at each tile seam.
Guaranteed live stock, in local metres:

    Prep drawers, pantry: Y=0.920, X=-0.440..0.440, Z=-0.255..0.195.
    Sink drying board:    Y=0.920, X= 0.124..0.454, Z=-0.229..0.155.
    Open wall shelf:      Y=1.495, X=-0.365..0.365, Z= 0.110..0.320.

Run with Python and Pillow:
    py -3 tools/art_pipeline/build_kitchen_wall_run.py
"""

from argparse import ArgumentParser
from math import sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw

from build_court_props import ROOT, Model
from build_gallery_fittings import rod
from build_highstreet_window_displays import tapered_section
from build_tract_shops import bar_pull, finish_maps, metal, upright_panel, wood


COUNTER_TOP = 0.920
COUNTER_FRONT = -0.370
COUNTER_BACK = 0.374
REAR = 0.390
TILE_FACE = 0.342


def ceramic_textures(folder):
    rng = Random(72043)
    terrazzo = Image.new("RGB", (512, 288))
    pixels = terrazzo.load()
    for row in range(terrazzo.height):
        for column in range(terrazzo.width):
            ripple = round(2.1 * sin(column / 37 + sin(row / 33)))
            shade = ripple + rng.randrange(-4, 5)
            pixels[column, row] = (221 + shade, 203 + shade, 171 + shade)
    draw = ImageDraw.Draw(terrazzo)
    flecks = [(154, 135, 106), (195, 175, 137), (197, 192, 166), (235, 225, 206)]
    for _ in range(850):
        x, y = rng.randrange(512), rng.randrange(288)
        dx, dy = rng.randrange(1, 5), rng.randrange(1, 4)
        draw.polygon([(x, y), (x + dx, y + 1), (x + dx - 1, y + dy)],
                     fill=rng.choice(flecks))
    terrazzo.save(folder / "kitchen-stone.jpg", quality=91, subsampling=0)

    # Eight ceramic squares meet the next module half a grout joint from each edge.
    tile = Image.new("RGB", (512, 112), (153, 149, 131))
    draw = ImageDraw.Draw(tile)
    ceramic = [(207, 204, 184), (222, 218, 198), (213, 211, 195), (229, 223, 204)]
    for y, height in [(0, 44), (45, 64)]:
        for index in range(8):
            x = index * 64
            glaze = ceramic[(index * 3 + y) % len(ceramic)]
            draw.rounded_rectangle((x + 2, y + 2, x + 61, y + height - 1),
                                   radius=3, fill=glaze)
            draw.line((x + 4, y + 3, x + 59, y + 3), fill=(238, 232, 211), width=2)
            draw.line((x + 4, y + height - 2, x + 59, y + height - 2),
                      fill=(185, 182, 163), width=2)
            if y == 45 and index % 4 == 1:
                draw.polygon([(x + 32, y + 15), (x + 43, y + 32),
                              (x + 32, y + 48), (x + 21, y + 32)],
                             fill=(112, 151, 139))
                draw.ellipse((x + 29, y + 29, x + 35, y + 35), fill=(224, 218, 189))
    tile.save(folder / "kitchen-ceramic.jpg", quality=93, subsampling=0)


def section_materials(model):
    return {
        "petrol": model.material("Petrol grey enamel", (0.20, 0.34, 0.35), 0.74,
                                 base="enamel.jpg", arm="enamel-arm.jpg"),
        "sage": model.material("Soft sage lacquer", (0.38, 0.49, 0.33), 0.74,
                               base="enamel.jpg", arm="enamel-arm.jpg"),
        "shadow": model.material("Deep green toe kicks and recesses", (0.071, 0.119, 0.113), 0.81),
        "walnut": wood(model, "Walnut side grain", (0.60, 0.43, 0.26)),
        "wood": wood(model, "Honey quarter-cut oak", (0.77, 0.57, 0.35)),
        "stone": model.material("Limestone laminate", (1, 1, 1), 0.67, base="kitchen-stone.jpg"),
        "cream": model.material("Rolled linen-coloured nose", (0.81, 0.73, 0.56), 0.67),
        "tile": model.material("Glazed ceramic field with inlay", (1, 1, 1), 0.58,
                               base="kitchen-ceramic.jpg"),
        "brass": metal(model, "Brushed brass fittings", (0.67, 0.53, 0.31)),
    }


def slab(model, material, left, right, front, rear, bottom, top, uv=(0, 0, 1, 1)):
    model.box(material, ((left + right) / 2, (bottom + top) / 2, (front + rear) / 2),
              (right - left, top - bottom, rear - front), uv)


def floor_case(model, mat, *, basin=False):
    for x in (-0.379, 0.379):
        for z in (-0.239, 0.239):
            tapered_section(model, mat["shadow"], x, z, 0, 0.119,
                            (0.177, 0.148), (0.165, 0.139))
    slab(model, mat["shadow"], -0.476, 0.476, -0.261, 0.351, 0.045, 0.154)
    case_top = 0.715 if basin else 0.875
    slab(model, mat["petrol"], -0.487, 0.487, -0.274, COUNTER_BACK, 0.133, case_top)
    for x in (-0.487, 0.487):
        model.box(mat["walnut"], (x, 0.493, 0.024), (0.018, 0.703, 0.647))
    slab(model, mat["walnut"], -0.477, 0.477, -0.321, -0.266, 0.146, 0.210)
    slab(model, mat["shadow"], -0.464, 0.464, -0.278, -0.262, 0.206, 0.837)

    # These exposed rails and the wall-side tile field have identical seam profiles.
    for left, right, front, rear in [
        (-0.500, 0.500, -0.356, -0.235),
        (-0.500, 0.500, 0.194, COUNTER_BACK),
        (-0.500, -0.436, -0.235, 0.194),
        (0.087, 0.500, -0.235, 0.194),
    ]:
        slab(model, mat["walnut"], left, right, front, rear, 0.854, 0.883)
    slab(model, mat["cream"], -0.500, 0.500, COUNTER_FRONT, -0.331, 0.877, 0.905)
    slab(model, mat["cream"], -0.500, 0.500, TILE_FACE, REAR, 0.895, 1.106)
    upright_panel(model, mat["tile"], 0, 1.002, 1.0, 0.172, TILE_FACE - 0.001)
    slab(model, mat["walnut"], -0.500, 0.500, TILE_FACE - 0.007, REAR, 1.090, 1.116)
    slab(model, mat["cream"], -0.500, 0.500, TILE_FACE - 0.004, REAR, 1.115, 1.122)


def worktop(model, stone, uv):
    slab(model, stone, -0.500, 0.500, COUNTER_FRONT, COUNTER_BACK,
         0.897, COUNTER_TOP, uv)


def inset_panel(model, mat, x, y, width, height, *, inset, uv):
    """Solid painted or wood fronts bordered with stiles of independent grain."""
    model.box(mat["walnut"], (x, y, -0.298), (width, height, 0.045), uv)
    model.box(inset, (x, y, -0.324), (width - 0.055, height - 0.060, 0.021), uv)
    model.box(mat["wood"], (x, y - height / 2 + 0.025, -0.338),
              (width - 0.059, 0.014, 0.010), uv)


def prep_drawers(folder):
    model = Model("kitchen72-prep-drawers", folder)
    mat = section_materials(model)
    floor_case(model, mat)
    worktop(model, mat["stone"], (0.0, 0.0, 1.0, 1.0))

    # Wide flour/linen drawers alternate the lacquer with a warm wood top rail.
    for y, height, uv in [(0.331, 0.222, (0.0, 0.0, 0.84, 0.65)),
                          (0.561, 0.219, (0.06, 0.25, 0.95, 0.91)),
                          (0.759, 0.163, (0.16, 0.1, 1.0, 0.84))]:
        inset_panel(model, mat, 0, y, 0.905, height, inset=mat["sage"], uv=uv)
        for x in (-0.207, 0.207):
            bar_pull(model, mat["brass"], x, y + 0.018, -0.346, 0.139)
    return model


def pantry_counter(folder):
    model = Model("kitchen72-pantry-counter", folder)
    mat = section_materials(model)
    floor_case(model, mat)
    worktop(model, mat["stone"], (0.09, 0.05, 0.92, 0.94))

    # Lower preserve doors and separate utensil drawers mark storage at a glance.
    weave = model.material("Perforated amber preserve panel", (0.86, 0.76, 0.60), 0.89,
                           base="perforated-hardboard.jpg")
    for x, uv in [(-0.229, (0.0, 0.10, 0.78, 0.87)), (0.229, (0.11, 0.0, 1.0, 0.75))]:
        inset_panel(model, mat, x, 0.423, 0.437, 0.431, inset=mat["petrol"], uv=uv)
        upright_panel(model, weave, x, 0.400, 0.325, 0.270, -0.336)
        bar_pull(model, mat["brass"], x, 0.587, -0.346, 0.116)
        inset_panel(model, mat, x, 0.744, 0.437, 0.166, inset=mat["wood"], uv=uv)
        bar_pull(model, mat["brass"], x, 0.751, -0.346, 0.127)
    return model


def sink_bowl(model, mat, lower, upper):
    def rim(rect):
        left, right, front, back, y = rect
        return [(left, y, back), (right, y, back), (right, y, front), (left, y, front)]

    low = rim(lower)
    high = rim(upper)
    for index in range(4):
        nxt = (index + 1) % 4
        model.quad(mat, (low[nxt], low[index], high[index], high[nxt]))
    model.quad(mat, low)


def sink_worktop(model, mat, steel):
    # Worktop is partitioned around the actual hole and the flush draining board.
    pieces = [
        (-0.500, -0.435, COUNTER_FRONT, COUNTER_BACK),
        (-0.435, 0.086, COUNTER_FRONT, -0.234),
        (-0.435, 0.086, 0.193, COUNTER_BACK),
        (0.086, 0.100, COUNTER_FRONT, COUNTER_BACK),
        (0.100, 0.480, COUNTER_FRONT, -0.245),
        (0.100, 0.480, 0.178, COUNTER_BACK),
        (0.480, 0.500, COUNTER_FRONT, COUNTER_BACK),
    ]
    for left, right, front, back in pieces:
        uv = ((left + 0.5), (front - COUNTER_FRONT) / (COUNTER_BACK - COUNTER_FRONT),
              (right + 0.5), (back - COUNTER_FRONT) / (COUNTER_BACK - COUNTER_FRONT))
        slab(model, mat["stone"], left, right, front, back, 0.897, COUNTER_TOP, uv)
    slab(model, mat["wood"], 0.100, 0.480, -0.245, 0.178, 0.897, COUNTER_TOP)
    for x in (0.111, 0.467):
        model.box(mat["walnut"], (x, 0.917, -0.030), (0.009, 0.008, 0.403))
    for z in (-0.236, 0.168):
        model.box(mat["walnut"], (0.289, 0.917, z), (0.349, 0.008, 0.006))

    for left, right, front, back in [
        (-0.435, -0.407, -0.234, 0.193), (0.060, 0.086, -0.234, 0.193),
        (-0.407, 0.060, -0.234, -0.210), (-0.407, 0.060, 0.166, 0.193),
    ]:
        slab(model, steel, left, right, front, back, 0.910, 0.925)


def service_sink(folder):
    model = Model("kitchen72-service-sink", folder)
    mat = section_materials(model)
    steel = model.material("Warm satin stainless steel", (0.58, 0.62, 0.62), 0.44, 0.59)
    drain = model.material("Dark drain fitting", (0.16, 0.187, 0.176), 0.60, 0.50)
    floor_case(model, mat, basin=True)
    sink_worktop(model, mat, steel)
    sink_bowl(model, steel, (-0.370, 0.018, -0.174, 0.128, 0.731),
              (-0.407, 0.060, -0.210, 0.166, 0.917))
    rod(model, drain, (-0.177, 0.731, -0.022), (-0.177, 0.739, -0.022), 0.045, 0.045, 24)
    for x, z in [(-0.177, -0.022), (-0.199, -0.022), (-0.155, -0.022),
                 (-0.177, -0.044), (-0.177, 0.0)]:
        rod(model, steel, (x, 0.739, z), (x, 0.741, z), 0.004, 0.004, 8)

    # Raised gooseneck and two separate stop taps leave the draining board free.
    tap = -0.176
    rod(model, steel, (tap, 0.920, 0.268), (tap, 0.945, 0.268), 0.049, 0.048, 18)
    spout = [(tap, 0.944, 0.268), (tap, 1.098, 0.268), (tap, 1.142, 0.248),
             (tap, 1.159, 0.211), (tap, 1.146, 0.171), (tap, 1.113, 0.145)]
    for lower, upper in zip(spout, spout[1:]):
        rod(model, steel, lower, upper, 0.016, 0.016, 16)
    rod(model, drain, spout[-1], (tap, 1.099, 0.140), 0.021, 0.018, 16)
    for x in (-0.315, -0.035):
        rod(model, steel, (x, 0.920, 0.251), (x, 0.961, 0.251), 0.033, 0.028, 14)
        model.box(mat["brass"], (x, 0.963, 0.251), (0.082, 0.020, 0.022))
    for x, uv in [(-0.232, (0.12, 0.0, 0.94, 0.86)), (0.232, (0.0, 0.19, 0.86, 1.0))]:
        inset_panel(model, mat, x, 0.461, 0.441, 0.506, inset=mat["sage"], uv=uv)
        bar_pull(model, mat["brass"], x, 0.655, -0.346, 0.137)
    model.box(mat["petrol"], (0, 0.770, -0.307), (0.893, 0.108, 0.040))
    return model


def wall_cupboard(folder):
    model = Model("kitchen72-wall-cupboard", folder)
    mat = section_materials(model)

    # Slim rear stiles give the shallow cupboard a floor support in the cutaway.
    # Keep the open stock shelf and the working side clear.
    for x in (-0.416, 0.416):
        model.box(mat["walnut"], (x, 0.655, 0.297), (0.065, 1.310, 0.093))
        model.box(mat["petrol"], (x, 0.024, 0.291), (0.070, 0.048, 0.117))
        tapered_section(model, mat["walnut"], x, 0.293, 1.281, 1.455,
                        (0.068, 0.117), (0.080, 0.181))
        model.box(mat["walnut"], (x, 1.703, 0.229), (0.071, 0.518, 0.322))
    slab(model, mat["petrol"], -0.416, 0.416, 0.285, 0.345, 0.146, 0.205)
    slab(model, mat["petrol"], -0.423, 0.423, 0.347, REAR, 1.409, 1.945)
    slab(model, mat["walnut"], -0.459, 0.459, 0.065, REAR, 1.447, 1.473)
    slab(model, mat["wood"], -0.442, 0.442, 0.073, 0.368, 1.474, 1.495)
    slab(model, mat["brass"], -0.420, 0.420, 0.066, 0.078, 1.465, 1.478)
    slab(model, mat["wood"], -0.438, 0.438, 0.075, 0.363, 1.674, 1.701)
    slab(model, mat["walnut"], -0.457, 0.457, 0.065, REAR, 1.942, 1.973)
    slab(model, mat["cream"], -0.454, 0.454, 0.065, 0.088, 1.952, 1.965)

    for x, uv in [(-0.205, (0.0, 0.19, 0.87, 0.95)), (0.205, (0.12, 0.0, 1.0, 0.82))]:
        model.box(mat["walnut"], (x, 1.815, 0.103), (0.385, 0.228, 0.067), uv)
        model.box(mat["sage"], (x, 1.814, 0.077), (0.317, 0.157, 0.024), uv)
        model.box(mat["brass"], (x, 1.758, 0.072), (0.092, 0.019, 0.014))
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as source:
        textures = Path(source)
        finish_maps(textures)
        ceramic_textures(textures)
        for build in (service_sink, prep_drawers, pantry_counter, wall_cupboard):
            build(textures).write(output)


if __name__ == "__main__":
    main()
