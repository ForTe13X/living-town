"""Rebuild original metre-scale hotel and motel frames, textiles, guest cases and bath fixtures."""

from argparse import ArgumentParser
from copy import deepcopy
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model
from build_parlor_seating import circle_part, rounded
from guest_bath import bathroom
from guest_floor import finish
from guest_linen import linens, textiles, turn_down_other_side


def wood(m):
    return m.material(
        "Guest-room quartered veneer", (1, 0.98, 0.94), 0.49, base="guest-oak.jpg"
    )


def legs(m, mat, xs, zs, height, width):
    for x in xs:
        for z in zs:
            circle_part(
                m,
                mat,
                (x, 0, z),
                [
                    (0, width * 0.66, width * 0.66),
                    (0.031, width * 0.72, width * 0.72),
                    (height * 0.76, width * 0.92, width * 0.92),
                    (height, width, width),
                ],
                12,
            )


def frame(folder, hotel, wide=False):
    extra = 0.87 if wide else 0
    span = "-double" if wide else ""
    m = Model("guest-" + ("hotel" if hotel else "motel") + span + "-bed", folder)
    oak = wood(m)
    dark = m.material("Dark stained rail", (0.115, 0.080, 0.055), 0.61)
    brass = m.material("Antiqued brass", (0.48, 0.34, 0.18), 0.42, 0.52)
    ticking = m.material(
        "Unbleached mattress ticking", (0.89, 0.87, 0.77), 0.93, base="percale.jpg"
    )
    legs(
        m,
        dark,
        [-(0.350 + extra / 2), 0.350 + extra / 2],
        [-0.764, 0.764],
        0.235,
        0.044,
    )
    m.box(dark, (0, 0.251, 0), (0.850 + extra, 0.213, 1.758))
    for side in (-1, 1):
        m.box(oak, (side * (0.429 + extra / 2), 0.285, 0), (0.033, 0.151, 1.824))
        m.box(oak, (0, 0.285, side * 0.88), (0.866 + extra, 0.151, 0.026))
    rounded(m, ticking, (0, 0.428, -0.014), (0.928 + extra, 0.231, 1.804), 0.064)
    for side in (-1, 1):
        m.box(
            ticking, ((0.456 + extra / 2) * side, 0.353, -0.016), (0.009, 0.013, 1.692)
        )
    if hotel:
        velvet = m.material("Deep teal upholstered inset", (0.164, 0.290, 0.286), 0.88)
        rounded(m, oak, (0, 0.666, 0.906), (0.962 + extra, 0.897, 0.068), 0.030)
        rounded(m, velvet, (0, 0.795, 0.857), (0.819 + extra, 0.469, 0.059), 0.033)
        for x in [-0.827, -0.410, 0, 0.410, 0.827] if wide else [-0.39, 0, 0.39]:
            m.box(oak, (x, 0.79, 0.821), (0.016, 0.425, 0.012))
        m.box(oak, (0, 1.124, 0.902), (0.984 + extra, 0.044, 0.104))
        m.box(brass, (0, 1.093, 0.857), (0.906 + extra, 0.009, 0.015))
    else:
        for x in (-(0.430 + extra / 2), 0.430 + extra / 2):
            m.box(oak, (x, 0.575, 0.895), (0.064, 0.814, 0.066))
        for y in [0.665, 0.790, 0.915]:
            m.box(oak, (0, y, 0.899), (0.91 + extra, 0.119, 0.052))
            m.box(dark, (0, y - 0.043, 0.866), (0.835 + extra, 0.008, 0.014))
        m.box(oak, (0, 0.998, 0.889), (0.970 + extra, 0.047, 0.081))
    return m


def pull(m, metal, x, y, z):
    for s in (-1, 1):
        m.box(metal, (x + s * 0.053, y, z), (0.015, 0.018, 0.035))
    m.box(metal, (x, y, z - 0.018), (0.129, 0.016, 0.013))


def cabinet(folder, large):
    m = Model("guest-" + ("drawer-stand" if large else "nightstand"), folder)
    oak = wood(m)
    edge = m.material("Dark edge band", (0.19, 0.121, 0.073), 0.51)
    brass = m.material("Worn brass drawer pulls", (0.58, 0.41, 0.19), 0.40, 0.54)
    w, d, h = (0.948, 0.645, 0.741) if large else (0.703, 0.566, 0.613)
    legs(m, oak, [-w * 0.39, w * 0.39], [-d * 0.36, d * 0.36], 0.126, 0.034)
    m.box(oak, (0, 0.335, 0), (w * 0.94, h - 0.147, d * 0.90))
    m.box(edge, (0, 0.128, 0), (w * 0.97, 0.060, d * 0.96))
    m.box(oak, (0, h - 0.023, 0), (w, 0.046, d))
    for i in range(2):
        y = 0.254 + i * (h - 0.167) / 2
        m.box(edge, (0, y, -d * 0.462), (w * 0.89, (h - 0.185) * 0.49, 0.022))
        m.box(oak, (0, y + 0.007, -d * 0.480), (w * 0.843, (h - 0.18) * 0.395, 0.033))
        pull(m, brass, 0, y + 0.032, -d * 0.512)
    return m


def wardrobe(folder):
    m = Model("guest-wardrobe", folder)
    oak = wood(m)
    dark = m.material("Deep cabinet shadow", (0.093, 0.077, 0.053), 0.83)
    brass = m.material("Hanging rail and ferrules", (0.51, 0.38, 0.22), 0.37, 0.65)
    m.box(oak, (0, 0.090, 0), (0.918, 0.150, 0.537))
    m.box(dark, (0, 1.01, 0.218), (0.863, 1.744, 0.048))
    for x in [-0.432, 0.432]:
        m.box(oak, (x, 1.03, 0), (0.048, 1.885, 0.525))
    m.box(oak, (0, 1.970, 0), (0.958, 0.083, 0.572))
    m.box(oak, (0.010, 1.03, -0.015), (0.035, 1.843, 0.49))
    # A louvred door shields the hanging bay. The other bay exposes three stocked shelves.
    m.box(oak, (-0.209, 1.032, -0.270), (0.396, 1.785, 0.046))
    for y in [0.391 + i * 0.091 for i in range(15)]:
        m.box(dark, (-0.210, y, -0.295), (0.306, 0.012, 0.008))
        m.box(oak, (-0.210, y + 0.021, -0.303), (0.317, 0.035, 0.019))
    pull(m, brass, -0.075, 1.026, -0.315)
    for y in [0.224, 0.719, 1.22, 1.70]:
        m.box(oak, (0.22, y - 0.017, -0.003), (0.388, 0.034, 0.486))
    return m


def desk(folder):
    m = Model("guest-writing-desk", folder)
    oak = wood(m)
    metal = m.material("Brushed drawer pulls", (0.50, 0.42, 0.29), 0.39, 0.52)
    legs(m, oak, [-0.392, 0.392], [-0.223, 0.223], 0.713, 0.037)
    m.box(oak, (0, 0.752, 0), (0.949, 0.054, 0.600))
    m.box(oak, (0, 0.664, 0.228), (0.847, 0.115, 0.036))
    for x in [-0.395, 0.395]:
        m.box(oak, (x, 0.662, 0), (0.039, 0.121, 0.448))
    m.box(oak, (0, 0.678, -0.221), (0.753, 0.090, 0.065))
    pull(m, metal, 0, 0.680, -0.266)
    return m


def mirror(folder):
    m = Model("guest-mirror", folder)
    metal = m.material("Nickel framed mirror", (0.53, 0.60, 0.61), 0.20, 0.76)
    glass = m.material("Silvered blue-grey glass", (0.51, 0.66, 0.68), 0.12, 0.47)
    m.box(metal, (0, 1.54, 0.444), (0.607, 0.665, 0.036))
    m.box(glass, (0, 1.54, 0.420), (0.571, 0.629, 0.014))
    # Narrow bevel and glancing reflection read at normal survey zoom.
    glint = m.material("Grazing silver edge", (0.68, 0.78, 0.77), 0.22, 0.36)
    m.quad(
        glint,
        [
            (-0.260, 1.234, 0.412),
            (-0.276, 1.234, 0.412),
            (0.106, 1.84, 0.412),
            (0.128, 1.84, 0.412),
        ],
    )
    return m


def water(folder):
    m = Model("guest-water-set", folder)
    glaze = m.material("Celadon slip glaze", (0.46, 0.65, 0.59), 0.25)
    cobalt = m.material("Glazed base and lip", (0.12, 0.28, 0.31), 0.27)
    pale = m.material("Porcelain cup interiors", (0.86, 0.82, 0.70), 0.30)
    circle_part(
        m,
        glaze,
        (0, 0, 0),
        [
            (0.004, 0.052, 0.050),
            (0.024, 0.065, 0.063),
            (0.126, 0.073, 0.071),
            (0.192, 0.041, 0.039),
            (0.221, 0.042, 0.041),
        ],
        24,
    )
    circle_part(m, cobalt, (0, 0.21, 0), [(0, 0.046, 0.043), (0.013, 0.047, 0.045)], 24)
    # Hand-shaped open carafe handle with a visible inner void.
    center = (0.062, 0.13)
    for i in range(16):
        a = 2 * pi * i / 16
        b = 2 * pi * (i + 1) / 16

        def at(t, r, z):
            return center[0] + r * cos(t), center[1] + 0.070 / 0.047 * r * sin(t), z

        for z in [-0.009, 0.009]:
            face = [at(a, 0.050, z), at(b, 0.050, z), at(b, 0.035, z), at(a, 0.035, z)]
            m.quad(glaze, face if z > 0 else list(reversed(face)))
        m.quad(
            glaze,
            [
                at(a, 0.050, -0.009),
                at(b, 0.050, -0.009),
                at(b, 0.050, 0.009),
                at(a, 0.050, 0.009),
            ],
        )
    for x, z in [(-0.121, -0.020), (0.065, -0.106)]:
        circle_part(
            m,
            pale,
            (x, 0, z),
            [(0.002, 0.031, 0.031), (0.060, 0.039, 0.039), (0.065, 0.039, 0.039)],
            20,
        )
        circle_part(
            m, cobalt, (x, 0.061, z), [(0, 0.037, 0.037), (0.004, 0.034, 0.034)], 20
        )
    return m


def alternate(doc):
    """Reuse geometry and woven texture for a quieter second dye lot."""
    if "-double-" in doc["meshes"][0]["name"]:
        doc["samplers"][0]["wrapS"] = 10497
    idx = next(
        i
        for i, v in enumerate(doc["materials"])
        if v["name"] in ("Jacquard runner", "Printed coverlet")
    )
    material = deepcopy(doc["materials"][idx])
    material["name"] += " / alternate dye"
    material["pbrMetallicRoughness"]["baseColorFactor"] = [0.77, 1.0, 0.70, 1.0]
    other = deepcopy(doc["meshes"][0])
    for p in other["primitives"]:
        if p["material"] == idx:
            p["material"] = len(doc["materials"])
    doc["materials"].append(material)
    doc["meshes"].append(other)
    doc["nodes"].append({"name": "alternate dye lot", "mesh": 1})
    doc["scenes"].append({"name": "alternate dye lot", "nodes": [1]})


def main():
    ap = ArgumentParser(description=__doc__)
    ap.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = ap.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        textiles(folder)
        for hotel in (False, True):
            for wide in (False, True):
                frame(folder, hotel, wide).write(out)
                for used in (False, True):
                    linens(folder, hotel, used, wide).write(
                        out, configure_scene=alternate
                    )
                    if used and wide:
                        turn_down_other_side(linens(folder, hotel, used, wide)).write(
                            out, configure_scene=alternate
                        )
        for m in [
            cabinet(folder, False),
            cabinet(folder, True),
            wardrobe(folder),
            desk(folder),
            mirror(folder),
            water(folder),
        ]:
            m.write(out)
        for kind in ("sink", "toilet", "tub", "shower"):
            bathroom(folder, kind).write(out)
        for kind in ("claret", "laurel", "tile"):
            finish(folder, kind).write(out)


if __name__ == "__main__":
    main()
