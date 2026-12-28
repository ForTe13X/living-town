"""Nominal workshop drawings. All dimensions are millimetres, +Z faces the customer.

Houdini consumes the closed, hard-edged stock and cuts the edge profiles.
The drawings and the layout declarations can be tested with plain Python.
"""

from dataclasses import dataclass, field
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
}


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def unit(a):
    length = sqrt(sum(v * v for v in a))
    return tuple(v / length for v in a)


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

    def loft(self, label, finish, rings, edge=0):
        """Closed section sweep. Wind the lower cap outward for Bevy."""
        n = len(rings[0])
        points = []
        faces = [tuple(range(n))]
        for ring in rings:
            assert len(ring) == n and n >= 3
            k = len(points)
            if k:
                for i in range(n):
                    j = (i + 1) % n
                    faces.append((k + i - n, k + i, k + j, k + j - n))
            points.extend(ring)
        faces.append(tuple(range(len(points) - 1, len(points) - n - 1, -1)))
        assert finish in FINISHES, finish
        self.parts.append(Part(label, finish, points, faces, edge))

    def box(self, label, finish, center, size, edge=0, *, pitch=0, roll=0, yaw=0):
        """A single solid cut from stock, with a bevel width in mm."""
        x, y, z = center
        w, h, d = (s / 2 for s in size)
        assert 0 <= edge < min(w, h, d)
        ax, ay, az = (v * tau / 360 for v in (pitch, yaw, roll))

        def transform(u, v, t):
            v, t = cos(ax) * v - sin(ax) * t, sin(ax) * v + cos(ax) * t
            u, t = cos(ay) * u + sin(ay) * t, -sin(ay) * u + cos(ay) * t
            u, v = cos(az) * u - sin(az) * v, sin(az) * u + cos(az) * v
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

    def turned(self, label, finish, base, profile, sides=12, axis=(0, 1, 0)):
        """Lathe a length/radius profile about any axis."""
        axis = unit(axis)
        start = (1, 0, 0) if abs(axis[0]) < 0.9 else (0, 0, 1)
        u = unit(cross(axis, start))
        v = cross(u, axis)
        rings = []
        for length, radius in profile:
            ring = []
            for i in range(sides):
                a = tau * i / sides
                ring.append(
                    tuple(
                        base[j]
                        + axis[j] * length
                        + radius * (cos(a) * u[j] + sin(a) * v[j])
                        for j in range(3)
                    )
                )
            rings.append(ring)
        self.loft(label, finish, rings)

    def tube(self, label, finish, start, end, radius, sides=8):
        axis = tuple(b - a for a, b in zip(start, end))
        length = sqrt(sum(v * v for v in axis))
        self.turned(label, finish, start, [(0, radius), (length, radius)], sides, axis)

    def tray(self, surface_y, usable_width, front_z, depth, headroom):
        """Local support plane and clear air volume for a live shelf row."""
        self.trays.append((surface_y, usable_width, front_z, depth, headroom))
