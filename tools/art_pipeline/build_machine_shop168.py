"""Original compact metalworking rigs. Coordinates are metres, +Z into the pad.

Movable meshes are exported around physical pivots. The native client supplies
their transforms and metal stock according to the worker at the signed machine.
"""

from argparse import ArgumentParser
from functools import cached_property
from math import cos, dist, pi, sin
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from build_court_props import ROOT, Model, cross, subtract, unit
from build_gallery_fittings import rod
from build_woodworks import axle, profile_box, turn
from PIL import Image


def finishes(folder):
    rng = Random(168)
    for filename, base, amplitude in [
        ("stone.png", (102, 96, 93), 21),
        ("enamel.png", (172, 184, 175), 5),
        ("ground.png", (204, 208, 204), 3),
    ]:
        im = Image.new("RGB", (128, 128))
        for y in range(im.height):
            stroke = rng.uniform(-10, 10) if filename == "ground.png" else 0
            for x in range(im.width):
                v = rng.gauss(0, amplitude) + stroke
                im.putpixel((x, y), tuple(max(0, min(255, round(c + v))) for c in base))
        im.save(folder / filename)


class Rig(Model):
    def __init__(self, suffix, folder):
        super().__init__("metal168-" + suffix, folder)
        self.texture_ids = {}
        self.lamp = None
        self.cast = self.material(
            "Oxide blue cast base", (0.16, 0.27, 0.32), 0.65, 0.32, base="enamel.png"
        )
        self.jacket = self.material(
            "Mineral grey cabinet enamel", (0.75, 0.79, 0.75), 0.55, 0.21, base="enamel.png"
        )
        self.oxide = self.material("Ochre bow and control guard", (0.75, 0.39, 0.12), 0.54, 0.20)
        self.dark = self.material("Recesses, gasket and rubber", (0.055, 0.072, 0.076), 0.79, 0.08)
        self.iron = self.material("Blued cast steel", (0.23, 0.27, 0.29), 0.53, 0.54)
        self.steel = self.material(
            "Ground steel", (0.83, 0.87, 0.88), 0.33, 0.70, base="ground.png"
        )

        self.cream = self.material("Instrument face", (0.88, 0.84, 0.68), 0.54)
        self.red = self.material("Stop switch", (0.66, 0.095, 0.048), 0.47)
        self.screen = self.material("Recessed LCD", (0.15, 0.33, 0.32), 0.36, 0.15)
        self.glass = self.material("Clear guard panel", (0.61, 0.78, 0.78), 0.18)
        self.materials[self.glass].update(alphaMode="BLEND", doubleSided=True)
        self.materials[self.glass]["pbrMetallicRoughness"]["baseColorFactor"][3] = 0.12

    def texture(self, filename):
        if filename not in self.texture_ids:
            self.texture_ids[filename] = super().texture(filename)
        return self.texture_ids[filename]

    @cached_property
    def stone(self):
        return self.material("Lapped granite", (0.79, 0.82, 0.84), 0.61, 0.03, base="stone.png")

    def feet(self, xs, zs, top):
        for x in xs:
            for z in zs:
                axle(self, self.dark, (x, 0.0175, z), 1, 0.035, 0.055)
                self.box(self.cast, (x, (top + 0.035) / 2, z), (0.066, top - 0.035, 0.066))

    def task_lamp(self, mount, elbow, lens, target):
        """One bracket, sealed lens and finite beam share the same local socket."""
        direction = unit(subtract(target, lens))
        up = unit(cross(direction, (1, 0, 0)))
        right = cross(up, direction)

        def corner(x, y, z):
            return tuple(lens[i] + right[i] * x + up[i] * y + direction[i] * z for i in range(3))

        back = corner(0, 0, -0.052)
        rod(self, self.iron, mount, elbow, 0.014, 0.014)
        rod(self, self.iron, elbow, back, 0.014, 0.014)
        rim = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
        face = [corner(x * 0.112, y * 0.041, 0) for x, y in rim]
        base = [corner(x * 0.084, y * 0.033, -0.055) for x, y in rim]
        self.quad(self.cast, list(reversed(base)))
        for i, j in [(0, 1), (1, 2), (2, 3), (3, 0)]:
            self.quad(self.iron, [base[i], base[j], face[j], face[i]])
        self.quad(self.iron, face)
        opal = self.material("Sealed work light diffuser", (0.86, 0.91, 0.84), 0.52)
        self.materials[opal]["emissiveFactor"] = [0.40, 0.43, 0.39]
        self.quad(opal, [corner(x * 0.102, y * 0.032, 0.001) for x, y in rim])

        # glTF spotlights face local -Z. Keep the emitter just clear of its diffuser.
        dx, dy, dz = direction
        reach = dist(lens, target)
        self.lamp = (corner(0, 0, 0.005), unit((dy, -dx, 0, 1 - dz)), reach)

    def configure_scene(self, doc):
        if self.lamp is None:
            return
        position, rotation, distance = self.lamp
        key = "KHR_lights_punctual"
        doc["extensionsUsed"] = [key]
        doc["extensions"] = {
            key: {
                "lights": [
                    {
                        "name": "Machine contact lamp",
                        "type": "spot",
                        "color": [0.98, 1.0, 0.93],
                        "intensity": 2300 * distance**2,
                        "range": 1.75 * distance,
                        "spot": {"innerConeAngle": 0.38, "outerConeAngle": 0.71},
                    }
                ]
            }
        }
        doc["nodes"][0]["children"] = [len(doc["nodes"])]
        doc["nodes"].append(
            {
                "name": "Work light socket",
                "translation": position,
                "rotation": rotation,
                "extensions": {key: {"light": 0}},
            }
        )

    def pendant(self, x, y, z, width):
        self.box(self.iron, (x, y, z), (width, 0.34, 0.11))
        self.box(self.jacket, (x, y, z - 0.059), (width - 0.036, 0.31, 0.015))
        self.box(self.screen, (x - 0.031, y + 0.059, z - 0.070), (width * 0.61, 0.106, 0.012))
        self.box(self.cream, (x - 0.047, y + 0.067, z - 0.078), (width * 0.36, 0.010, 0.003))
        for row in range(2):
            for col in range(3):
                self.box(
                    self.dark,
                    (x - width * 0.27 + col * 0.045, y - 0.034 - row * 0.037, z - 0.070),
                    (0.029, 0.019, 0.012),
                )
        axle(self, self.red, (x + width * 0.27, y - 0.081, z - 0.081), 2, 0.033, 0.028)

    def pan(self, x, y, z, w, d):
        self.box(self.iron, (x, y, z), (w, 0.033, d))
        for dx in [-1, 1]:
            self.box(self.cast, (x + dx * (w - 0.027) / 2, y + 0.035, z), (0.027, 0.068, d))
        self.box(self.cast, (x, y + 0.035, z + (d - 0.027) / 2), (w, 0.068, 0.027))


def cutoff(folder):
    m = Rig("cutoff", folder)
    m.feet([-0.09, 0.78], [0.04, 1.02], 0.23)
    m.box(m.cast, (0.35, 0.32, 0.55), (0.99, 0.38, 1.13))
    m.pan(0.35, 0.54, 0.55, 1.11, 1.26)
    # The stock lies across X. Two rollers support its left end at y=.635.
    for x in [-1.14, -0.64]:
        m.feet([x], [0.19, 0.54], 0.54)
        for z in [0.175, 0.555]:
            m.box(m.iron, (x, 0.55, z), (0.11, 0.14, 0.045))
        axle(m, m.steel, (x, 0.581, 0.365), 2, 0.35, 0.054)
    m.box(m.iron, (0.30, 0.594, 0.366), (0.85, 0.082, 0.46))
    for z in [0.207, 0.515]:
        m.box(m.steel, (0.31, 0.711, z), (0.48, 0.16, 0.073))
    axle(m, m.iron, (0.06, 0.69, 0.062), 2, 0.20, 0.037)
    axle(m, m.steel, (0.06, 0.69, -0.041), 2, 0.035, 0.084)
    for x in [0.18, 0.50]:
        m.box(m.jacket, (x, 0.67, 1.08), (0.095, 0.26, 0.18))
    axle(m, m.steel, (0.34, 0.735, 1.08), 0, 0.47, 0.069)
    rod(m, m.cast, (0.70, 0.55, 0.04), (0.70, 0.86, -0.21), 0.028, 0.028)
    rod(m, m.cast, (0.70, 0.86, -0.21), (0.17, 0.86, -0.21), 0.028, 0.028)
    m.pendant(0.14, 0.90, -0.24, 0.25)
    m.task_lamp((0.79, 0.56, 0.32), (0.79, 1.28, 0.32), (0.58, 1.30, 0.27), (0.315, 0.76, 0.36))
    return m


def bow(folder):
    m = Rig("bow", folder)
    # Wheel covers and bridge share the rear hinge, with a guarded gap at the throat.
    for z in [-0.89, -0.08]:
        axle(m, m.oxide, (0, 0.18, z), 0, 0.178, 0.194, 24)
        axle(m, m.jacket, (0.099, 0.18, z), 0, 0.021, 0.148, 24)
        axle(m, m.iron, (0.117, 0.18, z), 0, 0.024, 0.046)
        for i in range(5):
            angle = 2 * pi * i / 5
            axle(
                m,
                m.steel,
                (0.114, 0.18 + 0.108 * cos(angle), z + 0.108 * sin(angle)),
                0,
                0.015,
                0.012,
                8,
            )
    profile_box(
        m,
        m.oxide,
        (-0.089, 0.089),
        [(0.26, -0.91), (0.41, -0.92), (0.44, -0.72), (0.36, -0.15), (0.31, -0.03), (0.23, -0.06)],
    )
    # A finned induction motor drives the enclosed rear wheel from the other face.
    axle(m, m.cast, (-0.23, 0.20, -0.09), 0, 0.27, 0.096)
    for i in range(5):
        axle(m, m.iron, (-0.14 - i * 0.038, 0.20, -0.09), 0, 0.012, 0.112)
    m.box(m.cast, (-0.23, 0.312, -0.09), (0.12, 0.064, 0.091))
    for z in [-0.70, -0.29]:
        m.box(m.iron, (0, 0.114, z), (0.081, 0.19, 0.050))
    m.box(m.steel, (0, 0.017, -0.49), (0.010, 0.023, 0.49))
    rod(m, m.dark, (0.09, 0.29, -0.76), (0.09, 0.37, -0.69), 0.022, 0.022)
    rod(m, m.dark, (0.09, 0.37, -0.69), (0.09, 0.36, -0.49), 0.022, 0.022)
    return m


def turning(folder):
    m = Rig("turning", folder)
    m.feet([-0.87, 0.84], [0.03, 1.11], 0.19)
    m.box(m.cast, (-0.012, 0.39, 0.57), (1.92, 0.58, 1.23))
    m.box(m.iron, (-0.03, 0.77, 0.60), (1.87, 0.18, 1.20))
    m.pan(-0.02, 0.870, 0.56, 1.76, 1.01)
    # Back and end panels leave a true sight line through the operator window.
    m.box(m.jacket, (0, 1.29, 1.10), (1.89, 0.84, 0.09))
    for x in [-0.91, 0.89]:
        profile_box(
            m,
            m.jacket,
            (x - 0.044, x + 0.044),
            [(0.83, -0.01), (0.83, 1.12), (1.70, 1.12), (1.70, 0.32), (1.46, -0.01)],
        )
    m.box(m.jacket, (0, 1.665, 0.81), (1.88, 0.080, 0.66))
    m.box(m.iron, (-0.63, 1.106, 0.58), (0.39, 0.43, 0.51))
    m.box(m.cast, (-0.63, 1.28, 0.59), (0.41, 0.22, 0.54))
    for z in [0.47, 0.75]:
        m.box(m.steel, (0.18, 0.995, z), (0.93, 0.05, 0.052))
    # The tool nose reaches the outside of the live sleeve at x=-.195, z=.51.
    m.box(m.iron, (0.085, 1.057, 0.615), (0.35, 0.10, 0.37))
    m.box(m.steel, (0.085, 1.129, 0.590), (0.24, 0.053, 0.23))
    m.box(m.iron, (-0.027, 1.207, 0.55), (0.13, 0.14, 0.135))
    m.box(m.steel, (-0.134, 1.244, 0.499), (0.128, 0.038, 0.034))
    m.box(m.jacket, (-0.71, 1.285, 0.018), (0.41, 0.79, 0.10))
    m.box(m.jacket, (0.71, 1.285, 0.018), (0.37, 0.79, 0.10))
    m.box(m.iron, (0.020, 1.51, 0.034), (1.02, 0.055, 0.065))
    m.box(m.iron, (0.020, 1.039, 0.034), (1.02, 0.055, 0.065))
    for x in [-0.47, 0.51]:
        m.box(m.iron, (x, 1.274, 0.035), (0.047, 0.45, 0.064))
    m.box(m.glass, (0.02, 1.274, 0.036), (0.937, 0.427, 0.008))
    # The folded window continues back to the roof rail so the spindle stays enclosed.
    for left, right, finish in [
        (-0.94, -0.45, m.jacket),
        (-0.45, 0.50, m.glass),
        (0.50, 0.94, m.jacket),
    ]:
        profile_box(
            m,
            finish,
            (left, right),
            [(1.514, 0.015), (1.535, 0.025), (1.683, 0.502), (1.66, 0.502)],
        )
    m.box(m.dark, (0.461, 1.259, -0.012), (0.027, 0.22, 0.031))
    rod(m, m.iron, (0.74, 0.98, -0.04), (0.74, 0.98, -0.25), 0.031, 0.031)
    rod(m, m.iron, (0.74, 0.98, -0.25), (0.25, 0.98, -0.25), 0.031, 0.031)
    m.pendant(0.22, 0.96, -0.28, 0.34)
    for i in range(7):
        m.box(m.dark, (-0.70, 0.46 + i * 0.026, -0.055), (0.26, 0.011, 0.009))
    # The rear electrical enclosure and side access door read from reverse approaches.
    m.box(m.iron, (-0.38, 1.20, 1.18), (0.76, 0.66, 0.12))
    m.box(m.jacket, (-0.38, 1.20, 1.253), (0.71, 0.61, 0.028))
    m.box(m.dark, (-0.13, 1.19, 1.275), (0.021, 0.093, 0.016))
    for i in range(5):
        m.box(m.iron, (-0.51, 1.05 + i * 0.030, 1.273), (0.27, 0.010, 0.014))
    m.box(m.iron, (0.943, 1.26, 0.63), (0.026, 0.48, 0.49))
    m.box(m.jacket, (0.961, 1.26, 0.63), (0.016, 0.45, 0.46))
    m.box(m.dark, (0.973, 1.27, 0.45), (0.010, 0.075, 0.017))
    m.box(m.jacket, (0.09, 0.429, -0.057), (0.62, 0.31, 0.024))
    m.box(m.dark, (0.09, 0.481, -0.074), (0.13, 0.020, 0.012))
    m.task_lamp(
        (-0.06, 1.63, 0.78), (-0.06, 1.60, 0.77), (-0.10, 1.56, 0.66), (-0.245, 1.245, 0.61)
    )
    return m


def spindle(folder):
    m = Rig("spindle", folder)
    turn(
        m,
        m.iron,
        (0, 0, 0),
        0,
        [(-0.091, 0), (-0.091, 0.164), (-0.074, 0.18), (0.034, 0.18), (0.052, 0.147), (0.052, 0)],
        28,
    )
    for i in range(3):
        t = 2 * pi * i / 3
        for radius, length in [(0.111, 0.047), (0.080, 0.071)]:
            y, z = radius * cos(t), radius * sin(t)
            rod(m, m.steel, (0.048, y, z), (0.048 + length, y, z), 0.037, 0.030, 8)
    axle(m, m.dark, (0.056, 0, 0), 0, 0.010, 0.058)
    return m


def inspection(folder):
    m = Rig("inspection", folder)
    m.feet([-0.79, 0.03], [0.012, 0.54], 0.72)
    for z in [0.012, 0.54]:
        m.box(m.iron, (-0.38, 0.711, z), (0.91, 0.072, 0.062))
        m.box(m.cast, (-0.38, 0.21, z), (0.89, 0.037, 0.041))
    for x in [-0.79, 0.03]:
        m.box(m.iron, (x, 0.711, 0.277), (0.062, 0.072, 0.58))
    m.box(m.stone, (-0.38, 0.800, 0.277), (0.94, 0.10, 0.64))
    # The gauge slides vertically on a column behind the real sample socket.
    m.box(m.iron, (-0.17, 0.876, 0.105), (0.244, 0.052, 0.27))
    axle(m, m.steel, (-0.17, 1.085, 0.157), 1, 0.365, 0.025)
    axle(m, m.iron, (-0.17, 1.275, 0.157), 1, 0.027, 0.039)
    # The reference square has two ground faces and a fixed foot on the granite.
    m.box(m.steel, (-0.66, 0.863, 0.39), (0.16, 0.026, 0.057))
    m.box(m.steel, (-0.72, 0.929, 0.39), (0.031, 0.151, 0.048))
    # A side transfer tray sits outside the granite and outside the operator aisle.
    m.feet([-1.24, -1.02], [0.02, 0.52], 0.65)
    m.pan(-1.13, 0.69, 0.27, 0.39, 0.65)
    m.task_lamp(
        (-0.68, 0.85, 0.53), (-0.68, 1.24, 0.53), (-0.34, 1.24, 0.19), (-0.218, 0.99, 0.055)
    )
    return m


def gauge(folder):
    m = Rig("gauge", folder)
    m.box(m.iron, (0, 0.02, 0.092), (0.075, 0.059, 0.155))
    axle(m, m.steel, (0, 0.025, -0.012), 2, 0.044, 0.073, 24)
    axle(m, m.cream, (0, 0.025, -0.039), 2, 0.014, 0.064, 24)
    for i in range(8):
        angle = 2 * pi * i / 8
        m.box(
            m.iron, (0.050 * sin(angle), 0.025 + 0.050 * cos(angle), -0.049), (0.006, 0.008, 0.004)
        )
    rod(m, m.dark, (0, 0.025, -0.051), (0.022, 0.056, -0.051), 0.004, 0.003)
    axle(m, m.steel, (0, -0.068, 0), 1, 0.096, 0.008)
    return m


def transfer(folder):
    m = Rig("transfer", folder)
    m.feet([-0.32, 0.32], [-0.22, 0.22], 0.71)
    m.pan(0, 0.733, 0, 0.80, 0.57)
    for x in [-0.32, 0.32]:
        m.box(m.iron, (x, 0.37, 0), (0.052, 0.041, 0.48))
    for z in [-0.21, 0.21]:
        m.box(m.cast, (0, 0.36, z), (0.66, 0.045, 0.045))
    return m


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        finishes(folder)
        for build in [cutoff, bow, turning, spindle, inspection, gauge, transfer]:
            rig = build(folder)
            rig.write(args.output, configure_scene=rig.configure_scene)


if __name__ == "__main__":
    main()
