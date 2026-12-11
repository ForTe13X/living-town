"""Build the single-primitive clinical cabinet bases with original vertex colours.

Units are metres. The pivot is floor-centred, +Y is up and -Z is the working
side. Worktops reach .912 m and are .788 m wide across paired joins. The bases
leave the complete signed stock surfaces unoccupied.

Run with the Python standard library:
    py -3 tools/art_pipeline/build_fixture_pool_base.py
"""

from argparse import ArgumentParser
from pathlib import Path

from build_court_props import Model, ROOT


TOP_WIDTH = .788
TOP_HEIGHT = .912
TOP_THICKNESS = .046


def linear_byte(value):
    s = value / 255.0
    linear = s / 12.92 if s <= .04045 else ((s + .055) / 1.055) ** 2.4
    return round(linear * 255)


class Cabinet:
    """A shared matte finish with colour stored on the actual cabinet parts."""

    def __init__(self, name):
        self.model = Model(f"fixture-base-{name}", ROOT)
        self.material = self.model.material("Powder enamel and laminate", (1, 1, 1), .66, .08)
        self.colors = []

    def box(self, center, size, rgb):
        faces = self.model.faces[self.material]
        before = len(faces)
        self.model.box(self.material, center, size)
        rgba = (*map(linear_byte, rgb), 255)
        self.colors.extend([rgba] * ((len(faces) - before) * 4))

    def top(self, depth_center, depth, rgb):
        self.box((0, TOP_HEIGHT - TOP_THICKNESS / 2, depth_center),
                 (TOP_WIDTH, TOP_THICKNESS, depth), rgb)

    def write(self, output):
        def add_color(document):
            attributes = document["meshes"][0]["primitives"][0]["attributes"]
            assert len(self.colors) == self.model.accessors[attributes["POSITION"]]["count"]
            color = self.model.accessor(self.colors, "VEC4", "B", 5121, 34962)
            self.model.accessors[color]["normalized"] = True
            attributes["COLOR_0"] = color
            document["buffers"][0]["byteLength"] = len(self.model.binary)
            document["asset"]["generator"] = "Survival Lab clinical fixture bases"

        self.model.write(output, configure_scene=add_color)


def prep():
    cabinet = Cabinet("exam-prep")
    cabinet.box((0, .051, .022), (.708, .102, .493), (69, 79, 73))
    cabinet.box((0, .493, -.004), (.748, .744, .555), (105, 144, 137))
    cabinet.box((0, .862, -.014), (.758, .028, .572), (94, 117, 108))
    cabinet.box((0, .743, -.292), (.660, .145, .032), (174, 191, 170))
    cabinet.box((0, .747, -.3135), (.244, .013, .015), (199, 204, 199))
    for side in (-1, 1):
        cabinet.box((side * .173, .425, -.292), (.320, .467, .032), (181, 194, 174))
        cabinet.box((side * .0675, .574, -.3135), (.106, .013, .015), (199, 204, 199))
    cabinet.top(-.014, .618, (202, 193, 162))
    return cabinet


def records():
    cabinet = Cabinet("exam-records")
    cabinet.box((0, .055, .029), (.733, .110, .522), (64, 75, 71))
    cabinet.box((0, .489, .006), (.759, .764, .567), (86, 124, 123))
    cabinet.box((0, .483, -.283), (.682, .707, .012), (61, 75, 73))
    for y, height, shade in ((.272, .197, 85), (.481, .181, 89), (.684, .181, 88)):
        cabinet.box((0, y, -.297), (.655, height, .027), (shade, shade + 38, shade + 37))
        cabinet.box((.048, y + .041, -.318), (.198, .018, .020), (159, 166, 161))
    cabinet.top(-.012, .623, (209, 198, 175))
    return cabinet


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for build in (prep, records):
        build().write(args.output)


if __name__ == "__main__":
    main()
