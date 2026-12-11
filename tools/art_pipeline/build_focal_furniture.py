"""Build metre-scale period CRT receivers, programme screens and domestic low tables."""

from argparse import ArgumentParser
from copy import deepcopy
from itertools import pairwise
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model, cross, subtract, unit
from build_parlor_seating import circle_part
from focal_broadcasts import surfaces


def perimeter(w, h, radius):
    result = []
    for x, y, start in [
        (w / 2 - radius, h / 2 - radius, 0),
        (-w / 2 + radius, h / 2 - radius, 90),
        (-w / 2 + radius, -h / 2 + radius, 180),
        (w / 2 - radius, -h / 2 + radius, 270),
    ]:
        for i in range(5):
            t = (start + 90 * i / 4) * pi / 180
            result.append((x + radius * cos(t), y + radius * sin(t)))
    return result


def shell(m, mat, x, y, profiles):
    """Run rounded transverse sections back through the CRT case, or around a dial."""
    rims = [
        [(x + u, y + v, z) for u, v in perimeter(w, h, r)] for z, w, h, r in profiles
    ]
    for a, b in pairwise(rims):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            m.quad(mat, [a[i], a[j], b[j], b[i]])
    for ring, front in [(rims[0], True), (rims[-1], False)]:
        center = (x, y, ring[0][2])
        for i in range(0, len(ring), 2):
            segment = [ring[(i + j) % len(ring)] for j in range(3)]
            # The three intermediate points can be collinear on a straight edge.
            m.quad(mat, [center, *reversed(segment)] if front else [center, *segment])


def slab(m, mat, height, w, d, radius, thick):
    rim = perimeter(w, d, radius)
    lo = [(x, height - thick, z) for x, z in rim]
    hi = [(x, height, z) for x, z in rim]
    for i in range(len(lo)):
        j = (i + 1) % len(lo)
        m.quad(mat, [lo[i], hi[i], hi[j], lo[j]])
    for ring, up in [(hi, True), (lo, False)]:
        c = (0, ring[0][1], 0)
        for i in range(0, len(ring), 2):
            s = [ring[(i + j) % len(ring)] for j in range(3)]
            m.quad(mat, [c, *reversed(s)] if up else [c, *s])


def veneer(m, name="Quarter-sawn walnut", tint=(1, 0.98, 0.96)):
    return m.material(name, tint, 0.49, base="veneer.jpg")


def crt(folder, console):
    m = Model("focal-console" if console else "focal-receiver", folder)
    wood = veneer(m)
    dark = m.material("Air intake and sockets", (0.017, 0.021, 0.022), 0.80)
    black = m.material("Graphite injection molding", (0.069, 0.079, 0.078), 0.55)
    satin = m.material("Pewter trim and selector rims", (0.37, 0.38, 0.34), 0.37, 0.48)
    brass = m.material("Amber dial mark", (0.82, 0.53, 0.21), 0.45, 0.35)
    case = wood if console else black
    base = 0.185 if console else 0
    if console:
        for x in (-0.354, 0.354):
            for z in (-0.206, 0.206):
                circle_part(
                    m, wood, (x, 0, z), [(0, 0.035, 0.035), (0.143, 0.052, 0.046)], 12
                )
        slab(m, wood, 0.188, 0.927, 0.588, 0.034, 0.061)
    else:
        for x in (-0.33, 0.33):
            m.box(dark, (x, 0.017, 0), (0.086, 0.034, 0.392))
    # Front stands proud of a narrowing rear cone, with a second moulded service cover.
    shell(
        m,
        case,
        0,
        base + 0.314,
        [
            (-0.251, 0.856, 0.554, 0.041),
            (-0.236, 0.884, 0.578, 0.049),
            (0.073, 0.884, 0.578, 0.049),
            (0.176, 0.740, 0.503, 0.062),
            (0.291, 0.540, 0.384, 0.064),
        ],
    )
    shell(
        m,
        black,
        0,
        base + 0.313,
        [(0.288, 0.54, 0.383, 0.062), (0.300, 0.525, 0.371, 0.060)],
    )
    shell(
        m,
        dark,
        -0.042,
        base + 0.326,
        [(-0.268, 0.676, 0.487, 0.055), (-0.252, 0.701, 0.503, 0.049)],
    )
    shell(
        m,
        black,
        -0.042,
        base + 0.326,
        [(-0.271, 0.624, 0.454, 0.049), (-0.269, 0.666, 0.479, 0.055)],
    )
    # Lower fascia, horizontal speaker slots and small pushbutton row can be read from an angle.
    m.box(dark, (-0.03, base + 0.067, -0.256), (0.547, 0.048, 0.013))
    for n in range(4):
        m.box(case, (-0.03, base + 0.051 + n * 0.010, -0.267), (0.533, 0.005, 0.009))
    for i in range(6):
        m.box(satin, (-0.181 + 0.061 * i, base + 0.087, -0.265), (0.039, 0.008, 0.014))
    m.box(dark, (0.337, base + 0.307, -0.255), (0.111, 0.439, 0.014))
    for n in range(9):
        m.box(
            wood if console else black,
            (0.337, base + 0.137 + n * 0.018, -0.266),
            (0.092, 0.009, 0.012),
        )
    for y, r in [(0.398, 0.040), (0.475, 0.032)]:
        shell(
            m,
            satin,
            0.337,
            base + y,
            [(-0.285, 2 * r, 2 * r, r * 0.91), (-0.262, 2 * r, 2 * r, r * 0.91)],
        )
        m.box(brass, (0.337, base + y + r * 0.38, -0.287), (0.005, r * 0.64, 0.004))
    m.box(satin, (0.337, base + 0.333, -0.275), (0.051, 0.014, 0.011))
    for x in (-0.435, 0.435):
        for i in range(12):
            m.box(dark, (x, base + 0.382, -0.118 + i * 0.022), (0.013, 0.130, 0.008))
    for i in range(17):
        m.box(dark, (-0.275 + i * 0.033, base + 0.607, 0.010), (0.011, 0.004, 0.116))
    rear = m.material("Stamped back label", (0.48, 0.45, 0.36), 0.85)
    m.box(rear, (0.117, base + 0.310, 0.304), (0.109, 0.046, 0.005))
    m.box(dark, (0, base + 0.218, 0.306), (0.228, 0.045, 0.009))
    for x in [-0.07, -0.04, 0.038]:
        m.box(satin, (x, base + 0.222, 0.313), (0.014, 0.014, 0.006))
    return m


def receiver_stand(folder):
    m = Model("focal-tv-stand", folder)
    wood = veneer(m)
    shadow = m.material("Recessed case back", (0.090, 0.063, 0.046), 0.84)
    brass = m.material("Brass toe caps", (0.50, 0.32, 0.14), 0.39, 0.52)
    for x in (-0.365, 0.365):
        for z in (-0.224, 0.224):
            circle_part(
                m,
                wood,
                (x, 0, z),
                [(0.014, 0.033, 0.032), (0.112, 0.047, 0.044), (0.166, 0.048, 0.044)],
                12,
            )
            circle_part(
                m, brass, (x, 0, z), [(0, 0.033, 0.032), (0.018, 0.034, 0.033)], 12
            )
    slab(m, wood, 0.145, 0.933, 0.635, 0.037, 0.054)
    for x in (-0.425, 0.425):
        m.box(wood, (x, 0.337, 0.006), (0.045, 0.385, 0.571))
    m.box(shadow, (0, 0.323, 0.281), (0.811, 0.360, 0.030))
    # The open lower deck is a reservable supply tray. The receiver sits on the lipped upper deck.
    slab(m, wood, 0.548, 0.960, 0.655, 0.046, 0.049)
    for x in (-0.443, 0.443):
        m.box(wood, (x, 0.477, -0.160), (0.026, 0.039, 0.229))
    return m


def coffee(folder, glass):
    m = Model("focal-glass-table" if glass else "focal-walnut-table", folder)
    wood = veneer(m, tint=(0.86, 0.91, 0.90) if glass else (1.00, 0.99, 0.92))
    metal = m.material("Patinated brass ferrules", (0.48, 0.30, 0.12), 0.39, 0.58)
    for x in (-0.350, 0.350):
        for z in (-0.201, 0.201):
            circle_part(
                m,
                wood,
                (x, 0, z),
                [
                    (0.014, 0.025, 0.025),
                    (0.092, 0.032, 0.032),
                    (0.283, 0.038, 0.038),
                    (0.312, 0.044, 0.044),
                    (0.345, 0.037, 0.037),
                    (0.388, 0.043, 0.043),
                ],
                12,
            )
            circle_part(
                m, metal, (x, 0, z), [(0, 0.025, 0.025), (0.018, 0.026, 0.026)], 12
            )
    for z in (-0.204, 0.204):
        m.box(wood, (0, 0.34, z), (0.737, 0.057, 0.033))
        m.box(wood, (0, 0.162, z), (0.732, 0.023, 0.024))
    for x in (-0.350, 0.350):
        m.box(wood, (x, 0.342, 0), (0.036, 0.056, 0.424))
    # Individually jointed slats are visible through the glass and below the wood apron.
    for i in range(9):
        m.box(wood, (-0.312 + i * 0.078, 0.167, 0), (0.041, 0.018, 0.407))
    if glass:
        g = m.material(
            "Lightly smoked bevelled plate glass", (0.44, 0.65, 0.61), 0.15, 0.12
        )
        m.materials[g]["alphaMode"] = "BLEND"
        m.materials[g]["pbrMetallicRoughness"]["baseColorFactor"][3] = 0.18
        slab(m, g, 0.409, 0.935, 0.615, 0.087, 0.016)
        # Edge band receives strong grazing highlights independently of the transparent plane.
        e = m.material("Polished sea-green glass edge", (0.24, 0.46, 0.40), 0.19, 0.27)
        outline = perimeter(0.935, 0.615, 0.087)
        for i, (x, z) in enumerate(outline):
            a, b = outline[(i + 1) % len(outline)]
            m.quad(e, [(x, 0.393, z), (x, 0.401, z), (a, 0.401, b), (a, 0.393, b)])
        for x in (-0.350, 0.350):
            for z in (-0.201, 0.201):
                circle_part(
                    m,
                    metal,
                    (x, 0.384, z),
                    [(0, 0.047, 0.047), (0.009, 0.042, 0.042)],
                    12,
                )
    else:
        slab(m, wood, 0.388, 0.887, 0.582, 0.066, 0.025)
        slab(m, wood, 0.417, 0.938, 0.618, 0.082, 0.032)
    return m


def picture(folder):
    m = Model("focal-phosphor", folder)
    # The two bezels share a 4:3 tube. UV bend and sag belong to the physical glass.
    for index, name in enumerate(("cold", "weather", "local", "music", "test-card")):
        mat = m.material(
            name + " CRT phosphor",
            (1, 1, 1),
            (0.20 if index == 0 else 0.39),
            0.11,
            base=name + ".jpg",
        )
        if index:
            m.materials[mat]["emissiveTexture"] = {"index": mat}
            m.materials[mat]["emissiveFactor"] = [0.82, 0.82, 0.82]

    def position(u, v):
        a, b = 2 * u - 1, 1 - 2 * v
        x = -0.042 - 0.302 * a * (1 - 0.048 * b**6)
        y = 0.326 + 0.213 * b * (1 - 0.055 * a**6)
        z = -0.273 - 0.026 * (1 - a * a) * (1 - b * b)
        return x, y, z

    def vertex(i, j):
        u, v = i / 24, j / 18
        du = unit(subtract(position(u + 0.0002, v), position(u - 0.0002, v)))
        dv = unit(subtract(position(u, v - 0.0002), position(u, v + 0.0002)))
        return position(u, v), unit(cross(du, dv)), (*du, -1), (u, v)

    for i in range(24):
        for j in range(18):
            m.faces[0].append(
                [vertex(i, j + 1), vertex(i + 1, j + 1), vertex(i + 1, j), vertex(i, j)]
            )
    return m


def channels(doc):
    # Alternative complete scenes reuse the same UVs and curved surface geometry.
    for material in range(1, len(doc["materials"])):
        mesh = deepcopy(doc["meshes"][0])
        mesh["primitives"][0]["material"] = material
        doc["meshes"].append(mesh)
        name = doc["materials"][material]["name"]
        doc["nodes"].append({"name": name, "mesh": material})
        doc["scenes"].append({"name": name, "nodes": [material]})


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    out = parser.parse_args().output
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        surfaces(folder)
        for m in (
            crt(folder, False),
            crt(folder, True),
            receiver_stand(folder),
            coffee(folder, True),
            coffee(folder, False),
        ):
            m.write(out)
        picture(folder).write(out, configure_scene=channels)


if __name__ == "__main__":
    main()
