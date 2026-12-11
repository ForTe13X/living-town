"""Build original domestic bedroom GLBs. All dimensions are in world metres.

Floor furniture: tile-centred origin, +Y up, -Z front. Mounted pieces share
the floor datum, are centred along the wall, and project in -Z from its face.
Requires Pillow. Run with py -3 -B tools/art_pipeline/build_domestic76_bedroom.py.
"""

from argparse import ArgumentParser
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_bank_fittings import veneers
from build_court_props import ROOT, Model
from build_domestic76_bedroom_textures import cloth_maps, landscape_map, mirror_map
from build_gallery_fittings import rod
from build_highstreet_window_displays import tapered_section
from build_parlor_seating import circle_part, rounded
from build_tract_shops import bar_pull, upright_panel, wood
from guest_linen import cloth


PREFIX = "domestic76-bedroom-"


def hardwood(model):
    return (
        wood(model, "Honey walnut, quarter-cut grain", (0.69, 0.48, 0.31)),
        wood(model, "Stained walnut rails and posts", (0.46, 0.31, 0.20)),
    )


def cot(folder):
    model = Model(PREFIX + "cot", folder)
    face, rails = hardwood(model)
    brass = model.material("Old brass post fittings", (0.61, 0.47, 0.26), 0.46, 0.44)
    cotton = model.material("Unbleached cotton mattress ticking", (1, 1, 1), 0.94,
                            base="domestic-bedroom-cotton.jpg")
    pillow = model.material("Warm cream pillowcase", (1, 0.98, 0.92), 0.96,
                            base="domestic-bedroom-cotton.jpg")
    quilt = model.material("Blue-grey woven quilt and rust band", (1, 1, 1), 0.90,
                           base="domestic-bedroom-quilt.jpg")
    binding = model.material("Dark petrol saddle stitch binding", (0.12, 0.22, 0.24), 0.87)
    ribbon = model.material("Spice cotton folded seam", (0.61, 0.38, 0.26), 0.86)

    for x in (-0.333, 0.333):
        tapered_section(model, rails, x, -0.382, 0.00, 0.275, (0.045, 0.046), (0.062, 0.064))
        tapered_section(model, rails, x, 0.403, 0.00, 0.797, (0.046, 0.055), (0.062, 0.067))
        model.box(brass, (x, 0.737, 0.403), (0.064, 0.017, 0.068))
        tapered_section(model, face, x, 0.403, 0.788, 0.830, (0.066, 0.070), (0.058, 0.061))
        model.box(rails, (x, 0.217, -0.009), (0.052, 0.115, 0.747))
        model.box(face, (x * 1.024, 0.239, -0.016), (0.029, 0.014, 0.743))
    model.box(rails, (0, 0.220, -0.399), (0.640, 0.104, 0.055))
    model.box(rails, (0, 0.275, 0.402), (0.638, 0.117, 0.061))
    rounded(model, face, (0, 0.715, 0.402), (0.630, 0.053, 0.065), 0.009)
    model.box(rails, (0, 0.430, 0.402), (0.629, 0.045, 0.041))
    for x in (-0.239, -0.119, 0.0, 0.119, 0.239):
        top = 0.699 if x == 0 else 0.690
        model.box(face, (x, (top + 0.432) / 2, 0.403), (0.067, top - 0.432, 0.037))

    rounded(model, cotton, (0, 0.329, -0.013), (0.666, 0.130, 0.828), 0.029)
    rounded(model, cotton, (0, 0.381, -0.013), (0.681, 0.041, 0.839), 0.015)
    rounded(model, pillow, (-0.021, 0.448, 0.254), (0.485, 0.093, 0.239), 0.036, 0.08)
    rod(model, ribbon, (0.167, 0.456, 0.154), (0.167, 0.465, 0.341), 0.0025, 0.0025)

    def cover(u, v):
        across = 2 * u - 1
        x = 0.354 * across
        # The cloth stays on top of the ticking until it passes the rounded edge.
        side_drop = max(0, (abs(across) - 0.959) / 0.041)
        foot_drop = max(0, (v - 0.970) / 0.030)
        z = 0.126 - 0.574 * v + 0.013 * sin(u * pi) * (1 - v) ** 3
        y = (
            0.429
            + 0.010 * sin(u * pi) * sin(v * pi)
            + 0.0032 * sin(33 * u + 10 * v) * (0.35 + side_drop + foot_drop)
            - 0.069 * side_drop**1.7
            - 0.051 * foot_drop**1.5
        )
        return x, y, z

    cloth(model, quilt, cover, 34, 40)
    seam_sample = [i / 14 for i in range(15)]
    for points in (
        [cover(0, v) for v in seam_sample],
        [cover(1, v) for v in seam_sample],
        [cover(u, 1) for u in seam_sample],
    ):
        for start, end in zip(points[:-1], points[1:], strict=True):
            rod(model, binding, start, end, 0.0035, 0.0035, 6)
    rounded(model, ribbon, (0, 0.432, 0.129), (0.630, 0.018, 0.024), 0.007)
    return model


def books(model, x, y, z, colors, count):
    for index, color in enumerate(colors[:count]):
        width = 0.174 - 0.013 * index
        spine_z = z + 0.004 * index
        spine_y = y + index * 0.019
        center_x = x + 0.009 * index
        pages = model.material(f"Cream pages {color}", (0.75, 0.67, 0.50), 0.96)
        cover = model.material(f"Cloth-bound volume {color}", color, 0.91)
        model.box(pages, (center_x, spine_y + 0.010, spine_z), (width - 0.007, 0.017, 0.105))
        for yy in [spine_y + 0.002, spine_y + 0.018]:
            model.box(cover, (center_x, yy, spine_z), (width, 0.004, 0.113))
        model.box(cover, (center_x, spine_y + 0.010, spine_z - 0.055), (width, 0.020, 0.010))


def nightstand(folder, lamp):
    model = Model(PREFIX + ("nightstand-lamp" if lamp else "nightstand-books"), folder)
    face, rails = hardwood(model)
    brass = model.material("Worn brass with dull patina", (0.52, 0.39, 0.22), 0.44, 0.47)
    celadon = model.material("Moss-green ceramic glaze", (0.30, 0.43, 0.34), 0.38, 0.09)
    ivory = model.material("Oatmeal linen shade", (0.94, 0.83, 0.63), 0.89,
                           base="domestic-bedroom-cotton.jpg")
    top = 0.543
    for x in (-0.183, 0.183):
        for z in (-0.143, 0.143):
            tapered_section(model, rails, x, z, 0.0, 0.511, (0.026, 0.028), (0.042, 0.044))
    rounded(model, face, (0, top - 0.026, 0), (0.445, 0.052, 0.381), 0.009)
    model.box(rails, (0, 0.184, 0), (0.367, 0.033, 0.324))
    model.box(rails, (0, 0.340, 0.154), (0.365, 0.273, 0.026))
    for x in (-0.181, 0.181):
        model.box(rails, (x, 0.443, 0), (0.035, 0.097, 0.302))
    model.box(face, (0, 0.442, -0.142), (0.356, 0.086, 0.040))
    bar_pull(model, brass, 0, 0.445, -0.172, 0.104)
    palette = [(0.30, 0.43, 0.43), (0.48, 0.24, 0.18), (0.52, 0.45, 0.26)]
    books(model, -0.068, 0.200, -0.043, palette, 2)

    if lamp:
        center = (0.045, top, 0.034)
        circle_part(model, brass, center,
                    [(0, 0.067, 0.067), (0.014, 0.070, 0.070), (0.021, 0.059, 0.059)], n=16)
        circle_part(model, celadon, center,
                    [(0.017, 0.041, 0.041), (0.047, 0.055, 0.055), (0.084, 0.043, 0.043),
                     (0.104, 0.026, 0.026), (0.136, 0.017, 0.017)], n=18)
        circle_part(model, brass, center, [(0.131, 0.014, 0.014), (0.214, 0.014, 0.014)], n=12)
        circle_part(model, ivory, center, [(0.158, 0.102, 0.102), (0.322, 0.064, 0.064)], n=24)
        for y, radius in [(0.156, 0.102), (0.321, 0.064)]:
            circle_part(model, face, center, [(y, radius, radius), (y + 0.007, radius, radius)], n=24)
        books(model, -0.107, top, -0.060, palette, 1)
    else:
        books(model, 0.076, top, -0.022, list(reversed(palette)), 3)
        center = (-0.113, top, 0.049)
        circle_part(model, celadon, center,
                    [(0, 0.044, 0.041), (0.026, 0.065, 0.052), (0.076, 0.059, 0.047),
                     (0.115, 0.037, 0.034), (0.139, 0.027, 0.025)], n=18)
        circle_part(model, brass, center, [(0.134, 0.027, 0.025), (0.144, 0.030, 0.027)], n=18)
    return model


def landscape(folder):
    model = Model(PREFIX + "landscape", folder)
    face, rails = hardwood(model)
    paper = model.material("Unbleached picture mount", (0.82, 0.75, 0.60), 0.91)
    print_ink = model.material("River allotment print", (1, 1, 1), 0.94,
                               base="domestic-bedroom-landscape.jpg")
    y = 1.559
    model.box(rails, (0, y, -0.010), (0.635, 0.418, 0.020))
    model.box(paper, (0, y, -0.024), (0.572, 0.354, 0.009))
    for sign in (-1, 1):
        model.box(face, (sign * 0.306, y, -0.0225), (0.027, 0.417, 0.045))
        model.box(face, (0, y + sign * 0.196, -0.0225), (0.589, 0.028, 0.045))
        model.box(rails, (sign * 0.290, y, -0.035), (0.008, 0.360, 0.014))
        model.box(rails, (0, y + sign * 0.177, -0.035), (0.577, 0.008, 0.014))
    upright_panel(model, print_ink, 0, y + 0.004, 0.516, 0.299, -0.031)
    return model


def mirror(folder):
    model = Model(PREFIX + "mirror", folder)
    face, rails = hardwood(model)
    brass = model.material("Faint bevel in antique brass", (0.64, 0.49, 0.31), 0.46, 0.44)
    glass = model.material("Silvered pale blue glass", (1, 1, 1), 0.28, 0.14,
                           base="domestic-bedroom-silver.jpg")
    y = 1.302
    count = 36

    def point(rx, ry, z, index):
        angle = index * 2 * pi / count
        return rx * cos(angle), y + ry * sin(angle), z

    outer, bevel, inside, back = [
        [point(*section, index) for index in range(count + 1)]
        for section in (
            (0.215, 0.470, -0.046),
            (0.185, 0.438, -0.048),
            (0.178, 0.432, -0.041),
            (0.215, 0.470, 0.0),
        )
    ]
    for i in range(count):
        j = i + 1
        model.quad(face, [outer[i], bevel[i], bevel[j], outer[j]])
        model.quad(rails, [outer[i], outer[j], back[j], back[i]])
        model.quad(brass, [bevel[i], inside[i], inside[j], bevel[j]])
    for i in range(0, count, 2):
        points = [(0, y, -0.041), *(point(0.179, 0.433, -0.041, i + j) for j in (2, 1, 0))]
        model.quad(glass, points)
        model.faces[glass][-1] = [
            (p, n, t, (0.5 + p[0] / 0.358, 0.5 - (p[1] - y) / 0.866))
            for p, n, t, _ in model.faces[glass][-1]
        ]
    return model


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="survival-lab-domestic-bedroom-") as temp:
        maps = Path(temp)
        veneers(maps)
        cloth_maps(maps)
        landscape_map(maps)
        mirror_map(maps)
        for model in [cot(maps), nightstand(maps, True), nightstand(maps, False),
                      landscape(maps), mirror(maps)]:
            model.write(args.out)


if __name__ == "__main__":
    main()
