"""Nominal workshop drawings. All dimensions are millimetres, +Z faces the customer.

Houdini consumes the closed, hard-edged stock and cuts the edge profiles.
The drawings and the layout declarations can be tested with plain Python.
"""

from dataclasses import dataclass, field
from functools import lru_cache
from itertools import chain
from math import cos, sin, sqrt, tau

# Preview swatches are also the fallback colours for the game. Dye lots
# named timber, stain, coat, band and wool can follow the site's design.
FINISHES = {
    "timber": "b17d4d",
    "stain": "663f2b",
    "veneer": "dbb381",
    "coat": "316467",
    "band": "c79042",
    "wool": "a64240",
    "dark": "263039",
    "iron": "49535c",
    "steel": "a7b0b2",
    "chrome": "deded3",
    "brass": "ce9b43",
    "ivory": "efe4c7",
    "bone": "e9e6da",
    "porcelain": "eeeef0",
    "mint": "91c8bd",
    "teal": "247678",
    "signal": "d45a36",
    "oxide": "923f2e",
    "spruce": "345b4c",
    "navy": "25405c",
    "honey": "e2b75c",
    "linen": "f2eddf",
    "paper": "f9f5e0",
    "screen": "172e34",
    "glow": "72d2c9",
    "ink": "372938",
    "tape": "c59455",
    "leather": "804731",
    "rubber": "202326",
    "plaster": "c6bfa9",
    "opal": "f5e6c4",
    "frost": "dfe5eb",
    "etched": "fff0da",
}

EMITTERS = {"opal": "reading", "frost": "task", "etched": "landing"}


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def unit(a):
    length = sqrt(sum(v * v for v in a))
    return tuple(v / length for v in a)


@lru_cache(maxsize=64)
def _sweep_faces(n, count, wrap):
    """Every sweep with the same section count has the same winding."""
    faces = [] if wrap else [tuple(range(n))]
    for row in range(1, count):
        k = row * n
        for i in range(n):
            j = (i + 1) % n
            faces.append((k + i - n, k + i, k + j, k + j - n))
    if wrap:
        # A hollow sleeve returns along the bore. A cap would seal the shaft.
        k = (count - 1) * n
        for i in range(n):
            j = (i + 1) % n
            faces.append((k + i, i, j, k + j))
    else:
        faces.append(tuple(range(count * n - 1, (count - 1) * n - 1, -1)))
    return tuple(faces)


@lru_cache(maxsize=128)
def _radials(axis, sides):
    """The direction of a lathe cut is shared by every profile ring."""
    start = (1, 0, 0) if abs(axis[0]) < 0.9 else (0, 0, 1)
    u = unit(cross(axis, start))
    v = cross(u, axis)
    result = []
    for i in range(sides):
        a = tau * i / sides
        c, s = cos(a), sin(a)
        result.append(tuple(c * x + s * y for x, y in zip(u, v)))
    return tuple(result)



@dataclass
class Part:
    label: str
    finish: str
    points: list
    faces: list
    edge: int


@dataclass
class Drawing:
    name: str
    width: int
    depth: int
    parts: list[Part] = field(default_factory=list)
    trays: list = field(default_factory=list)
    # Top of a weight-bearing surface below the actor's pelvis.
    contact: tuple[str, int, int, int, int] | None = None

    # Half width, lower and upper edges, and depth of the lit picture.
    picture: tuple[int, int, int, int] | None = None

    drive: tuple | None = None
    slide: tuple | None = None
    # First movable part, backrest probe (half spacing, height) and pull in mm.
    # Zero as the first index denotes a chair beside a separate table.
    chair: tuple[int, int, int, int] | None = None
    # Index of the first optional part fastened to the wall behind the unit.
    wall: int | None = None
    # Two marks on the elevation in panel order. The cook intersects the
    # finished surface to recover depth, including bevels and switch caps.
    controls: tuple[tuple[int, int], tuple[int, int]] | None = None
    # Gap point and radius in millimetres. Houdini finds both ends of
    # the vertical free span between a jet and its receiving surface.
    jets: list[tuple[int, int, int, int]] = field(default_factory=list)
    # Downward casting probes for detachable objects and their handles.
    pads: list[tuple[str, int, int, int]] = field(default_factory=list)

    @property
    def diffusers(self):
        # Emissive finishes identify actual pieces, independently of the
        # room, furniture type or the order of the triangles in the mesh.
        lights = [
            (p.label.replace(" ", "_"), EMITTERS[p.finish])
            for p in self.parts
            if p.finish in EMITTERS
        ]
        if len({k for k, _ in lights}) != len(lights):
            raise ValueError(f"Ambiguous diffuser in {self.name}")
        return lights

    def sleep_surface(self, x, y, z, pillow_z):
        """The pelvis and both pillow probes share the occupied centre line."""
        self.contact = ("sleep", x, y, z, 0)
        self.pads.extend(("pillow", x, pillow_z + dz, 24) for dz in (-50, 50))

    def reading_light(self, x, y, z):
        """Shielded headboard light, relative to the front of the upholstery."""
        self.box("bracket", "stain", (x, y, z - 29), (84, 112, 64), 12)
        self.box("hood", "brass", (x, y + 26, z + 19), (111, 56, 83), 16)
        self.box("lens", "opal", (x, y - 10, z + 23), (98, 27, 66), 11)

    def wall_mount(self):
        """Keep the lower cabinet and all functional contacts on the floor unit."""
        if self.wall is not None or not self.parts or self.drive or self.slide:
            raise ValueError(f"Invalid wall mount in {self.name}")
        self.wall = len(self.parts)

    def runner(self, grip, *, rise=0, extension=0):
        """A lifting shutter or a sliding tray, with travel in millimetres."""
        if (
            self.slide
            or self.drive
            or self.wall is not None
            or min(rise, extension) < 0
            or bool(rise) == bool(extension)
        ):
            raise ValueError(f"Invalid runner in {self.name}")
        moving = Drawing(self.name + "_slide", self.width, self.depth)
        self.slide = (grip, rise, extension, moving)
        return moving

    def spindle(self, pivot, axis, rpm):
        """One independently moving assembly in the same millimetre frame."""
        if (
            self.slide
            or self.drive
            or self.wall is not None
            or axis not in (0, 1, 2)
            or not 0 < abs(rpm) <= 180
        ):
            raise ValueError(f"Invalid drive in {self.name}")
        moving = Drawing(self.name + "_spindle", self.width, self.depth)
        self.drive = (pivot, axis, rpm, moving)
        return moving

    def loft(self, label, finish, rings, edge=0, *, wrap=False):
        """Closed section sweep. Wind the lower cap outward for Bevy."""
        n = len(rings[0])
        assert n >= 3 and all(len(ring) == n for ring in rings)
        points = list(chain.from_iterable(rings))
        # Only immutable indices are shared. The artist owns both lists.
        faces = list(_sweep_faces(n, len(rings), wrap))
        assert finish in FINISHES, finish
        self.parts.append(Part(label, finish, points, faces, edge))

    def box(self, label, finish, center, size, edge=0, *, pitch=0, roll=0, yaw=0):
        """A single solid cut from stock, with a bevel width in mm."""
        x, y, z = center
        w, h, d = (s / 2 for s in size)
        assert 0 <= edge < min(w, h, d)
        ax, ay, az = (v * tau / 360 for v in (pitch, yaw, roll))
        cx, sx = cos(ax), sin(ax)
        cy, sy = cos(ay), sin(ay)
        cz, sz = cos(az), sin(az)

        def transform(u, v, t):
            v, t = cx * v - sx * t, sx * v + cx * t
            u, t = cy * u + sy * t, -sy * u + cy * t
            u, v = cz * u - sz * v, sz * u + cz * v
            return (x + u, y + v, z + t)

        self.loft(
            label,
            finish,
            [
                [transform(u, v, t) for u, t in ((-w, -d), (w, -d), (w, d), (-w, d))]
                for v in (-h, h)
            ],
            edge,
        )

    def turned(
        self, label, finish, base, profile, sides=12, axis=(0, 1, 0), *, wrap=False
    ):
        """Lathe a length/radius profile about any axis."""
        axis = unit(axis)
        directions = _radials(axis, sides)
        rings = []
        for length, radius in profile:
            x, y, z = (b + a * length for a, b in zip(axis, base))
            rings.append([
                (x + radius * dx, y + radius * dy, z + radius * dz)
                for dx, dy, dz in directions
            ])
        self.loft(label, finish, rings, wrap=wrap)

    def tube(self, label, finish, start, end, radius, sides=8):
        axis = tuple(b - a for a, b in zip(start, end))
        length = sqrt(sum(v * v for v in axis))
        self.turned(label, finish, start, [(0, radius), (length, radius)], sides, axis)

    def tray(self, surface_y, usable_width, front_z, depth, headroom):
        """Local support plane and clear air volume for a live shelf row."""
        self.trays.append((surface_y, usable_width, front_z, depth, headroom))
