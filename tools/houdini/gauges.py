"""Validate the quantized mesh consumed by Bevy. Runs in hython or Python."""

import json
from collections import Counter
from math import ceil, cos, inf, sin, sqrt, tau
from struct import Struct

from joinery import EMITTERS, FINISHES, cross

MAGIC = b"SLFIT001"
HEADER = Struct("<8sI")
VERTEX = Struct("<3h3b2B")
TRIANGLE = Struct("<3H")


def delta(b, a):
    return b[0] - a[0], b[1] - a[1], b[2] - a[2]


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def intersects(face, lo, hi):
    """Positive penetration of a triangle into an open axis-aligned box.

    Test the three box normals first. Most parts are well outside a tray.
    Work in twice the millimetres for exact half-widths and projections.
    """
    a, b, c = face
    for i in range(3):
        if (a[i] <= lo[i] and b[i] <= lo[i] and c[i] <= lo[i]) or (
            a[i] >= hi[i] and b[i] >= hi[i] and c[i] >= hi[i]
        ):
            return False
    centre = tuple(a + b for a, b in zip(lo, hi))
    extent = delta(hi, lo)
    points = [delta(tuple(2 * k for k in p), centre) for p in face]
    edges = [delta(points[i], points[i - 1]) for i in range(3)]
    axes = [cross(edges[0], edges[1])]
    for x, y, z in edges:
        axes.extend(((0, z, -y), (-z, 0, x), (y, -x, 0)))
    for axis in axes:
        if any(axis):
            projection = [dot(p, axis) for p in points]
            radius = dot(tuple(map(abs, axis)), extent)
            if min(projection) >= radius or max(projection) <= -radius:
                return False
    return True


def supports(face, x, z):
    """Is a local point on or inside this upward horizontal triangle?"""
    for i, (px, _, pz) in enumerate(face):
        qx, _, qz = face[i - 1]
        if (px - qx) * (z - qz) > (pz - qz) * (x - qx):
            return False
    return True


def inspect_tray(name, row, faces):
    y, w, front, d, h = row
    # Half millimetres are exact. The separating-axis test doubles
    # the coordinates only for the faces passing its bounds check.
    lo = (-w / 2, y, front - d)
    hi = (w / 2, y + h, front)
    decks = []
    for face in faces:
        if face[0][1] == face[1][1] == face[2][1] == y:
            if cross(delta(face[1], face[0]), delta(face[2], face[0]))[1] > 0:
                decks.append(face)
        elif intersects(face, lo, hi):
            raise ValueError(f"{name} at {y} mm obstructed by {face}")
    # Test the front and rear edges and every column centre at each depth.
    for i in range(13):
        x = w * (i - 6) / 12
        for j in range(7):
            z = front - d * j / 6
            if not any(supports(f, x, z) for f in decks):
                raise ValueError(f"{name} missing support at {(x, y, z)}")


def inspect_drive(name, drive, footprint, faces):
    """Bound the whole rotation with a conservative box, not sampled poses."""
    axis = drive["axis"]
    pivot = drive["pivot"]
    if axis not in (0, 1, 2) or not 0 < abs(drive["rpm"]) <= 180:
        raise ValueError(f"Invalid spindle speed or axis in {name}")
    transverse = [j for j in range(3) if j != axis]
    split = drive["triangle"]
    moving = [p for face in faces[split:] for p in face]
    r = ceil(sqrt(max(sum((p[j] - pivot[j]) ** 2 for j in transverse) for p in moving)))
    lo, hi = [x - r for x in pivot], [x + r for x in pivot]
    lo[axis] = min(p[axis] for p in moving)
    hi[axis] = max(p[axis] for p in moving)
    w, d = footprint
    if (
        any(abs(p[0]) * 2 > w or abs(p[2]) * 2 > d for p in (lo, hi))
        or lo[1] <= 0
        or hi[1] > 2400
    ):
        raise ValueError(f"Spindle escapes {name}")
    fixed = faces[:split]
    if any(intersects(face, lo, hi) for face in fixed):
        raise ValueError(f"Obstructed drive in {name} {lo}..{hi}")
    # A drive shaft must actually meet a bearing or the motor housing.
    a, b = transverse

    def bearing(group, end):
        for face in group:
            if all(p[axis] == end for p in face):
                plane = [(p[a], p[axis], p[b]) for p in face]
                if any(
                    supports(tri, pivot[a], pivot[b]) for tri in (plane, plane[::-1])
                ):
                    return True
        return False

    if not any(
        bearing(fixed, end) and bearing(faces[split:], end)
        for end in (lo[axis], hi[axis])
    ):
        raise ValueError(f"Floating drive in {name}")
    return lo, hi


def inspect_controls(name, controls, fixed, sweep):
    """Touch both controls from the working side, clear of all moving parts."""
    if len(controls) != 2 or not 180 <= controls[1][0] - controls[0][0] <= 550:
        raise ValueError(f"Bad hand spacing in {name}")
    for x, y, z in controls:
        if not (abs(x) <= 520 and 990 <= y <= 1540 and 180 <= z <= 350):
            raise ValueError(f"Control outside reach in {name}")
        # Quantization can move each vertex by half a millimetre.
        small = (x - 2, y - 2, z - 2), (x + 2, y + 2, z + 2)
        air = (x - 32, y - 32, z + 18), (x + 32, y + 32, 550)
        if not any(intersects(f, *small) for f in fixed) or any(
            intersects(f, *air) for f in fixed
        ):
            raise ValueError(f"Unusable control surface in {name}")
        if sweep and all(a <= d and b >= c for a, b, c, d in zip(*air, *sweep)):
            raise ValueError(f"Control reaches through a drive in {name}")


def inspect_lights(drawing, lights, vertices, wall):
    """Every piece of luminous glass owns exactly one tight local box."""
    roles = [mode for _, mode in drawing.diffusers]
    if [lamp[0] for lamp in lights] != roles:
        raise ValueError(f"Wrong light assignments in {drawing.name}")
    finishes = {i: EMITTERS[k] for i, k in enumerate(FINISHES) if k in EMITTERS}
    spans = []
    for mode, *box in lights:
        if len(box) != 6 or any(type(x) is not int for x in box):
            raise ValueError(f"Malformed light bounds in {drawing.name}")
        lo, hi = box[:3], box[3:]
        if any(a >= b for a, b in zip(lo, hi)):
            raise ValueError(f"Empty light in {drawing.name}")
        spans.append((mode, lo, hi, []))
    for index, v in enumerate(vertices):
        if v[6] not in finishes:
            continue
        if wall and index < wall["vertex"]:
            raise ValueError(f"Light left on freestanding unit in {drawing.name}")
        owners = [
            points
            for mode, lower, upper, points in spans
            if mode == finishes[v[6]]
            and all(a <= x <= b for x, a, b in zip(v[:3], lower, upper))
        ]
        if len(owners) != 1:
            raise ValueError(f"Unbound light surface in {drawing.name}")
        owners[0].append(v[:3])
    for _, lo, hi, points in spans:
        if not points or any(
            min(axis) != a or max(axis) != b for axis, a, b in zip(zip(*points), lo, hi)
        ):
            raise ValueError(f"Loose light bounds in {drawing.name}")


def inspect_jets(name, jets, faces, wall):
    def fixed(face, x, y, z):
        return (
            all(abs(v[1] - y) <= 1 for v in face)
            and cross(delta(face[1], face[0]), delta(face[2], face[0]))[1] > 0
            and supports(face, x, z)
        )

    supports_jet = faces[: wall["triangle"]] if wall else faces
    for i, (x, top, z, low, r) in enumerate(jets):
        if (
            not 2 <= r <= 12
            or not 75 <= top - low <= 2250
            or any(
                (x - a) ** 2 + (z - c) ** 2 < (r + w) ** 2 for a, _, c, _, w in jets[:i]
            )
        ):
            raise ValueError(f"Bad water span in {name}")
        if not any(fixed(face, x, low, z) for face in supports_jet) or not any(
            fixed(face[::-1], x, top, z) for face in supports_jet
        ):
            raise ValueError(f"Detached jet at {(x, top, z, low)} in {name}")
        if any(
            intersects(face, (x - r, low + 1, z - r), (x + r, top - 1, z + r))
            for face in faces
        ):
            raise ValueError(f"Obstructed jet in {name}")


MODULE_CLEARANCE = 580


def inspect_entry(contact, jets, sill, faces, depth):
    """Check boot support and the vertical sweep above the surveyed rim."""
    if not contact or contact[0] != "stand":
        if sill is not None:
            raise ValueError("An entry step needs a standing mark")
        return
    if not sill or not jets:
        raise ValueError("Missing entry survey or shower head")
    _, x, y, z, turns = contact
    near, far, rise = sill
    if (
        turns
        or not 0 < y <= rise <= 500
        or not z + 284 < near <= far <= depth // 2
        or near == far
        and rise > y
        or any(abs(base - y) > 1 for _, _, _, base, _ in jets)
        or abs(sum(j[0] - x for j in jets) / len(jets)) > 8
        or abs(sum(j[2] - z for j in jets) / len(jets) - 89) > 8
    ):
        raise ValueError("Standing mark, spray and step disagree")
    bearing = [
        face
        for face in faces
        if all(abs(v[1] - y) <= 1 for v in face)
        and cross(delta(face[1], face[0]), delta(face[2], face[0]))[1] > 0
    ]
    # A shoe reaches 263 mm from the rig axis. Leave room to turn the
    # tallest character in both directions on a raised entry.
    sole = [
        (dx, dz)
        for dx in (-222, -150, -90, -40, 40, 90, 150, 222)
        for dz in (-84, 0, 110, 230)
    ]
    sole.extend(
        (round(r * cos(a * tau / 48)), round(r * sin(a * tau / 48)))
        for a in range(48)
        for r in (100, 200, 284)
    )
    if not all(
        any(supports(face, x + dx, z + dz) for face in bearing) for dx, dz in sole
    ):
        raise ValueError("Unsupported foot on tray")
    if any(
        intersects(f, (x - 234, rise + 2, z), (x + 234, 675, depth // 2))
        or intersects(f, (x - 222, y + 2, z - 84), (x + 222, 675, z + 230))
        for f in faces
    ):
        raise ValueError("Foot lane intersects the fitting")
    if rise == y:
        # Check the measured end of the tread against the packed mesh.
        # A bevel can lose a millimetre before the ray height rounds down.
        def supported(at):
            return all(
                any(supports(face, dx, at) for face in bearing)
                for dx in range(x - 234, x + 235, 26)
            )

        if (
            not supported(near - 12)
            or supported(near + 12)
            or not any(
                intersects(f, (x - 234, 0, far - 3), (x + 234, y, far + 3))
                for f in faces
            )
            or any(
                intersects(f, (x - 234, 0, far + 5), (x + 234, y, depth // 2))
                for f in faces
            )
        ):
            raise ValueError("Surveyed step disagrees with tray")
    elif not any(
        intersects(f, (x - 234, rise - 2, near), (x + 234, rise + 2, far))
        for f in faces
    ):
        raise ValueError("No bearing for the entry height")


def inspect_module(drawing, module, planes, faces, loads, x, y, z):
    """A named attachment carries the entire rectangular load from the catalogue."""
    a, b = module.width / 2, module.depth / 2
    if any(abs(x - u) < a + w and abs(z - v) < b + d for u, v, w, d in loads):
        raise ValueError(f"Overlapping loads in {drawing.name}")
    loads.append((x, z, a, b))
    for i in range(-4, 5):
        for j in range(-6, 7):
            if not any(supports(f, x + a * i / 4, z + b * j / 6) for f in planes):
                raise ValueError(f"Unsupported load {module.name} on {drawing.name}")
    lo, hi = (x - a, y + 2, z - b), (x + a, y + MODULE_CLEARANCE, z + b)
    if any(intersects(f, lo, hi) for f in faces):
        raise ValueError(f"Obstructed load {module.name} on {drawing.name}")


def inspect_pillow(pads, faces, contact):
    """The two probes must describe the actual incline, clear across the skull."""
    if not contact or contact[0] != "sleep" or len(pads) != 2:
        raise ValueError("Missing pillow contact")
    _, cx, seat, cz, _ = contact
    (_, ax, ay, az, _), (_, bx, by, bz, _) = pads
    if (
        ax != cx
        or bx != cx
        or not 80 <= bz - az <= 130
        or not 595 <= cz - (az + bz) / 2 <= 650
        or not 0 <= ay - by <= (bz - az) * 0.28
        or not seat + 88 <= by <= ay <= seat + 170
    ):
        raise ValueError("Unusable pillow incline")
    # Intersect the vertical line with each upward-facing triangle, then
    # check the topmost hit. A higher obstruction also fails the gauge.
    upper = []
    for face in faces:
        a, b, c = face
        nx, ny, nz = cross(delta(b, a), delta(c, a))
        if ny > 0 and max(v[1] for v in face) > seat + 58:
            upper.append((face, nx / ny, nz / ny))
    for x in range(cx - 72, cx + 73, 24):
        for z in (az - 16, az, (az + bz) / 2, bz, bz + 16):
            top = max(
                (
                    face[0][1] - u * (x - face[0][0]) - v * (z - face[0][2])
                    for face, u, v in upper
                    if supports(face, x, z)
                ),
                default=0,
            )
            if abs(top - (ay + (by - ay) * (z - az) / (bz - az))) > 2:
                raise ValueError("Unsupported pillow contact")


def inspect_pads(drawing, pads, faces, modules, contact):
    loads = []
    if len(pads) != len(drawing.pads):
        raise ValueError(f"Missing support pad in {drawing.name}")
    if any(role == "pillow" for role, *_ in drawing.pads):
        inspect_pillow(pads, faces, contact)
    for i, (role, x, y, z, r) in enumerate(pads):
        # The modeller can move a support inside its platform. The
        # receiving instrument specifies the minimum level footprint.
        expected, _, _, radius = drawing.pads[i]
        if (
            role != expected
            or r != radius
            or any(
                (x - a) ** 2 + (z - c) ** 2 < (r + w) ** 2 for _, a, _, c, w in pads[:i]
            )
        ):
            raise ValueError(f"Incompatible pad in {drawing.name}")
        if role == "pillow":
            continue
        planes = [
            face
            for face in faces
            if all(abs(v[1] - y) <= 1 for v in face)
            and cross(delta(face[1], face[0]), delta(face[2], face[0]))[1] > 0
        ]
        if role in modules:
            inspect_module(drawing, modules[role], planes, faces, loads, x, y, z)
            continue
        for j in range(25):
            a = tau * j / 24
            extent = r if j < 24 else 0
            px, pz = x + extent * cos(a), z + extent * sin(a)
            if not any(supports(face, px, pz) for face in planes):
                raise ValueError(
                    f"Unsupported {role} in {drawing.name} at {(x, y, z, r)}"
                )
        h = {"lift": 18, "bite": 25, "grip": 55, "food": 105, "hob": 320}[role]
        # Inscribed strips approximate the disk conservatively for
        # obstruction checks without claiming the square around a hob.
        for j in range(-8, 8):
            span = r * sqrt(1 - (min(abs(j), abs(j + 1)) / 8) ** 2)
            lo, hi = (
                (x - span, y + 2, z + j * r / 8),
                (x + span, y + h, z + (j + 1) * r / 8),
            )
            if any(intersects(face, lo, hi) for face in faces):
                raise ValueError(f"Occluded {role} in {drawing.name}")


def inspect_slide(drawing, slide, footprint, trays, faces):
    """Sweep a closed assembly through its travel and check pickup access."""
    name = drawing.name
    rise, extension = slide["rise"], slide["extension"]
    x, y, z = slide["grip"]
    fixed = faces[: slide["triangle"]]
    moving = faces[slide["triangle"] :]
    corners = list(zip(*(p for f in moving for p in f), strict=True))
    lo = tuple(map(min, corners))
    hi = tuple(map(max, corners))
    top = max(p[1] for f in fixed for p in f)
    if (
        len(trays) != 1
        or min(rise, extension) < 0
        or bool(rise) == bool(extension)
        or bool(extension) != bool(drawing.slide[2])
        or not -240 <= x <= -55
        or not 735 <= y <= y + rise <= 1400
        or rise > 500
        or hi[1] + rise > top
        or hi[2] + extension > 680
    ):
        raise ValueError(f"Panel or grip outside the usable range in {name}")
    a, w, front, depth, h = trays[0]
    rear = front - depth
    if (
        w < 280
        or h < 150
        or depth < 60
        or z <= front
        or lo[0] > -w // 2
        or hi[0] < w // 2
        or lo[1] > a
        or hi[1] < a + h
    ):
        raise ValueError(f"Panel does not cover the shelf in {name}")

    # Include the reserved payload. The item moves with a drawer but
    # stays behind a shutter until a hand can reach it through the front.
    if extension:
        inspect_tray(name, trays[0], moving)
        if rear + extension < footprint[1] // 2 + 35 or rear < lo[2]:
            raise ValueError(f"Tray does not clear the worktop in {name}")
        gap = (16, a + 2, rear), (w // 2, hi[1] + 160, front)
        obstacles = moving
    else:
        inspect_tray(name, trays[0], fixed)
        if y < 890 or lo[2] <= front or lo[1] + rise < a + h:
            raise ValueError(f"Panel cannot expose the shelf in {name}")
        gap = (16, a + 2, rear), (w // 2, a + h, footprint[1] // 2 + 100)
        obstacles = fixed
    sweep_hi = (hi[0], hi[1] + rise, hi[2] + extension)
    if any(intersects(f, lo, sweep_hi) for f in fixed):
        raise ValueError(f"Obstructed slide in {name}")
    if any(intersects(f, *gap) for f in obstacles):
        raise ValueError(f"Blocked pickup in {name}")
    grip = (x - 2, y - 2, z - 2), (x + 2, y + 2, z + 2)
    hand = (x - 34, y - 34, z + 6), (x + 34, y + 34 + rise, 730)
    if not any(intersects(f, *grip) for f in moving) or any(
        intersects(f, *hand) for f in faces
    ):
        raise ValueError(f"Blocked or detached slide handle in {name}")


def inspect_chair(drawing, chair, faces):
    """Check both hand contacts and a straight retreat from under the table."""
    name = drawing.name
    fixed = faces[: chair["triangle"]]
    moving = faces[chair["triangle"] :]
    if (not fixed) != (drawing.chair[0] == 0):
        raise ValueError(f"Bad chair partition in {name}")
    if not 300 <= chair["pull"] <= 420 or chair["pull"] != drawing.chair[3]:
        raise ValueError(f"Bad chair travel in {name}")
    grips = chair["grips"]
    if len(grips) != 2 or not 200 <= grips[1][0] - grips[0][0] <= 390:
        raise ValueError(f"Bad backrest spacing in {name}")
    for x, y, z in grips:
        small = (x - 2, y - 2, z - 2), (x + 2, y + 2, z + 2)
        air = (x - 24, y - 24, z + 14), (x + 24, y + 24, drawing.depth)
        if not (
            700 <= y <= 950
            and any(intersects(f, *small) for f in moving)
            and not any(intersects(f, *air) for f in moving)
        ):
            raise ValueError(f"Unusable backrest in {name}")
    if not fixed:
        return
    # Prove separation along +Z in height bands. Each band includes
    # whole triangles wherever they cross either limit. The feet,
    # cushion and rails can only get farther from the fixed geometry.
    for lo in range(0, 1000, 100):
        def section(group):
            for f in group:
                if min(v[1] for v in f) <= lo + 100 and max(v[1] for v in f) >= lo:
                    yield from (v[2] for v in f)
        if max(section(fixed), default=-inf) >= min(section(moving), default=inf):
            raise ValueError(f"Blocked chair travel in {name}")



def inspect_bridge(trays, faces):
    """Protect the space above the user and the decor mount on the crown."""
    if (
        len(trays) != 2
        or any(h < 130 or w < 730 or d < 420 for _, w, _, d, h in trays)
        or min(v[1] for f in faces for v in f) != 0
        or max(v[1] for f in faces for v in f) != 350
    ):
        raise ValueError("Invalid bed cabinet clearance")
    inspect_tray("wardrobe crown", (350, 690, 245, 380, 150), faces)


_TRUNDLE = ("daybed", "bed_sled", "bed_leaf")


def inspect_trundle(parts):
    """Sweep the folded carriage under the bed, then lift outside the apron."""
    if not parts:
        return
    if parts.keys() != set(_TRUNDLE):
        raise ValueError("Incomplete trundle assembly")
    head, base, leaf = (parts[k] for k in _TRUNDLE)
    (_, hx, hy, hz, ha), (_, lx, ly, lz, la) = (
        info["contact"] for info, _ in (head, leaf)
    )
    ((_, x, y, z, _),) = base[0]["pads"]
    # The bars are centred on the pair of 96 mm rails. Leave 4 mm
    # above the pull and keep their top rollers on the leaf's base.
    moving = [p for _, faces in (base, leaf) for f in faces for p in f]
    folded = max(p[1] for f in base[1] for p in f) + 4
    height = folded + max(p[1] for f in leaf[1] for p in f)
    half = max(abs(p[0]) for p in moving)
    back = min(p[2] for p in moving)
    front = max(p[2] for p in moving)
    parked = 490 - front
    extended = max(p[2] for f in head[1] for p in f) + 7 - back
    if (
        hx
        or lx
        or ha
        or la
        or x
        or z
        or not 300 <= hz <= 470
        or not -410 <= lz <= -175
        or not 24 <= folded - y <= 60
        or not 200 <= hy - ly - y <= 395
        or parked + back < -495
        or extended + front > 1490
        or not 910 <= extended <= 1040
    ):
        raise ValueError("Unusable trundle travel or contact")
    lo, hi = (
        (-half - 3, 0, parked + back - 3),
        (half + 3, height + 3, extended + front + 3),
    )
    if any(intersects(f, lo, hi) for f in head[1]):
        raise ValueError("Obstructed trundle bay")
    rails = [
        f
        for f in base[1]
        if all(abs(p[1] - y) <= 1 for p in f)
        and cross(delta(f[1], f[0]), delta(f[2], f[0]))[1] > 0
    ]
    if not all(
        any(supports(f, sx * a, sz * b) for f in rails)
        for a in (305, 355)
        for b in range(150, 266, 5)
        for sx in (-1, 1)
        for sz in (-1, 1)
    ):
        raise ValueError("Unsupported trundle lift")


def unpack_parts(kit):
    """Index each model once, with identical bounds for the cache and gauges."""
    if len(kit) < HEADER.size:
        raise ValueError("Missing fitting header")
    magic, size = HEADER.unpack_from(kit)
    offset = HEADER.size + size
    if magic != MAGIC or offset > len(kit):
        raise ValueError("Unexpected fitting format or header length")
    header = json.loads(kit[HEADER.size : offset])
    if not isinstance(header, dict) or not isinstance(header.get("models"), list):
        raise ValueError("Invalid fitting catalogue")
    if header.get("finishes") != [[k, v] for k, v in FINISHES.items()]:
        raise ValueError("Unexpected fitting finish schedule")
    parts = {}
    for info in header["models"]:
        if not isinstance(info, dict):
            raise ValueError("Invalid fitting record")
        name = info.get("name")
        n, m = info.get("vertices"), info.get("triangles")
        if not isinstance(name, str) or not name:
            raise ValueError("Invalid fitting name")
        if not all(type(v) is int and 0 < v <= 65535 for v in (n, m)):
            raise ValueError(f"Invalid fitting counts in {name}")
        end = offset + n * VERTEX.size + m * TRIANGLE.size
        if name in parts or end > len(kit):
            raise ValueError(f"Invalid or duplicate fitting {name}")
        parts[name] = info, bytes(kit[offset:end])
        offset = end
    if offset != len(kit):
        raise ValueError("Trailing fitting data")
    return parts


def checked_faces(name, vertices, triangles, split, label):
    """Check the winding at each corner. Coincident hard edges still meet
    even when their two triangles use different normals or finishes.
    """
    xyz = [v[:3] for v in vertices]
    normals = [v[3:6] for v in vertices]
    edges = Counter()
    faces = []
    for i, (a, b, c) in enumerate(triangles):
        if max(a, b, c) >= len(vertices):
            raise ValueError(f"Unknown vertex in triangle {i} of {name}")
        if split:
            cut = split["vertex"]
            if i < split["triangle"]:
                valid = a < cut and b < cut and c < cut
            else:
                valid = a >= cut and b >= cut and c >= cut
            if not valid:
                raise ValueError(f"Mixed {label} and fixed faces in {name}")
        p, q, r = xyz[a], xyz[b], xyz[c]
        normal = cross(delta(q, p), delta(r, p))
        if (
            dot(normal, normals[a]) <= 0
            or dot(normal, normals[b]) <= 0
            or dot(normal, normals[c]) <= 0
        ):
            raise ValueError(
                f"Inverted or collapsed triangle {i} in {name} at {(p, q, r)}, "
                f"normals {[normals[j] for j in (a, b, c)]}"
            )
        edges[r, p] += 1
        edges[p, q] += 1
        edges[q, r] += 1
        faces.append((p, q, r))
    if any(edges[b, a] != weight for (a, b), weight in edges.items()):
        raise ValueError(f"Open or flipped edges in {name}")
    return faces



class ValidationSession:
    """Keep only the last fully checked kit in a live Houdini process."""

    def __init__(self):
        self._plan = None
        self._parts = {}

    def validate(self, data, drawings):
        # Inspect actual scene triangles below. Nominal stock contributes
        # only its lights to the gauges. Retain all other fields, including
        # the nested moving drawings and footprints of attached modules.
        def measurements(drawing):
            return {**vars(drawing), "parts": drawing.diffusers}

        plan = json.dumps(
            (drawings, list(FINISHES.items())), default=measurements, allow_nan=False
        )
        checked = {}
        previous = self._parts if self._plan == plan else {}
        count = _validate(data, drawings, previous, checked)
        self._plan, self._parts = plan, checked
        return count


def validate(data, drawings):
    """Always perform a full inspection on the command line."""
    return _validate(data, drawings, {}, None)


def _validate(data, drawings, previous, checked):
    """Keep artist edits inside the plan and the working air space clear."""
    parts = unpack_parts(data)
    catalogue = {d.name: d for d in drawings}
    modules = {
        role: catalogue[role]
        for drawing in drawings
        for role, *_ in drawing.pads
        if role in catalogue
    }
    if parts.keys() != catalogue.keys() or len(catalogue) != len(drawings):
        raise ValueError("Incomplete fitting catalogue")
    changed = set(parts)
    if checked is not None:
        for name, (info, mesh) in parts.items():
            row = json.dumps(info, allow_nan=False), mesh
            checked[name] = row
            if previous.get(name) == row:
                changed.remove(name)
        # A pull-out bed has one swept volume across three objects. A
        # change to any one member requires all three to pass together.
        if changed.intersection(_TRUNDLE):
            changed.update(_TRUNDLE)
    count = 0
    trundle = {}
    for name, (info, mesh) in parts.items():
        if name not in changed:
            count += info["triangles"]
            continue
        drawing = catalogue[name]
        w, d = info["footprint"]
        n, m = info["vertices"], info["triangles"]
        if (w, d) != (drawing.width, drawing.depth):
            raise ValueError(f"Bad fitting dimensions in {name}")
        cut = VERTEX.size * n
        view = memoryview(mesh)
        vertices = list(VERTEX.iter_unpack(view[:cut]))
        if min(v[1] for v in vertices) != 0:
            raise ValueError(f"Bad floor contact in {name}")
        if name in modules and max(p[1] for p in vertices) > MODULE_CLEARANCE:
            raise ValueError(f"Load too tall in {name}")
        for x, y, z, a, b, c, finish, light in vertices:
            if (
                2 * abs(x) > w
                or 2 * abs(z) > d
                or y > 2400
                or finish >= len(FINISHES)
                or light < 100
            ):
                raise ValueError(f"Bad corner in {name} at {(x, y, z)}")
            if not 125**2 <= a * a + b * b + c * c <= 129**2:
                raise ValueError(f"Bad normal in {name}")
        drive = info.get("drive")
        slide = info.get("slide")
        wall = info.get("wall")
        chair = info.get("chair")
        if (
            (slide is not None) != bool(drawing.slide)
            or (drive is not None) != bool(drawing.drive)
            or (wall is not None) != (drawing.wall is not None)
            or (chair is not None) != bool(drawing.chair)
            or sum(p is not None for p in (drive, slide, wall, chair)) > 1
        ):
            raise ValueError(f"Missing or unexpected assembly in {name}")
        split = next((s for s in (drive, slide, wall, chair) if s is not None), None)
        label = "spindle" if drive else "panel" if slide else "chair" if chair else "wall assembly"
        if split is not None and not (
            isinstance(split, dict)
            and type(split.get("triangle")) is int
            and type(split.get("vertex")) is int
            and (
                (0 < split["triangle"] < m and 0 < split["vertex"] < n)
                or (chair is not None and split["triangle"] == split["vertex"] == 0)
            )
        ):
            raise ValueError(f"Invalid {label} partition in {name}")
        faces = checked_faces(
            name, vertices, TRIANGLE.iter_unpack(view[cut:]), split, label
        )
        if chair:
            inspect_chair(drawing, chair, faces)
        sweep = inspect_drive(name, drive, (w, d), faces) if drive else None
        if slide:
            inspect_slide(drawing, slide, (w, d), info["trays"], faces)
        controls = info.get("controls")
        if bool(controls) != bool(drawing.controls):
            raise ValueError(f"Missing or unexpected controls in {name}")
        if controls:
            inspect_controls(
                name, controls, faces[: drive["triangle"]] if drive else faces, sweep
            )
        jets = info.get("jets", [])
        if len(jets) != len(drawing.jets):
            raise ValueError(f"Water outlet count changed in {name}")
        inspect_lights(drawing, info.get("lights", []), vertices, wall)
        if wall:
            # Keep the low cabinet below a normal sill, apart from the tap.
            cut = wall["vertex"]
            if (
                max(v[1] for v in vertices[:cut]) > 1100
                or min(v[1] for v in vertices[cut:]) < 850
            ):
                raise ValueError(f"Unusable freestanding installation in {name}")
        inspect_jets(name, jets, faces, wall)
        stationary = faces[: chair["triangle"]] if chair else faces
        inspect_pads(drawing, info.get("pads", []), stationary, modules, info.get("contact"))
        contact = info.get("contact")
        inspect_entry(contact, jets, info.get("sill"), faces, d)
        if bool(contact) != bool(drawing.contact):
            raise ValueError(f"Contact count changed in {name}")
        if contact:
            purpose, x, y, z, turns = contact
            if purpose != drawing.contact[0] or turns not in range(4):
                raise ValueError(f"Wrong contact role or heading for {name}")
            exposed = any(
                all(abs(v[1] - y) <= 1 for v in face)
                and cross(delta(face[1], face[0]), delta(face[2], face[0]))[1] > 0
                and supports(face, x, z)
                for face in (faces[chair["triangle"] :] if chair else faces)
            )
            if not exposed or any(
                intersects(f, (x - 45, y + 1, z - 45), (x + 45, y + 180, z + 45))
                for f in faces
            ):
                raise ValueError(f"Unusable {purpose} surface at {(x, y, z)} in {name}")
        picture = info.get("picture")
        if bool(picture) != bool(drawing.picture):
            raise ValueError(f"Missing or unexpected picture in {name}")
        if picture:
            x, lo, hi, z = picture
            # Worldgen tests a 35 mm mask at the narrowest legal width.
            # The visible aperture must fit that sightline and the case.
            if not (
                x == hi - lo
                and 0 < x <= 875
                and 0 < lo < hi < 1000
                and 2 * z == d
                and max(v[1] for v in vertices) == 1000
                and not any(
                    intersects(f, (-x, lo, z - 8), (x, hi, z + 1)) for f in faces
                )
            ):
                raise ValueError(f"Unusable picture in {name}")
        if name == "linen_bridge":
            inspect_bridge(info["trays"], faces)
        if name in _TRUNDLE:
            trundle[name] = info, faces
        count += len(faces)
        if len(info["trays"]) != len(drawing.trays):
            raise ValueError(f"Wrong number of decks in {name}")
        previous_top = 0
        for row in info["trays"]:
            y, width, z, depth, h = row
            if (
                not 0 < width <= w
                or not 0 < depth <= d
                or 2 * max(abs(z), abs(z - depth)) > d
                or y <= previous_top
                or not 0 < h <= 2400 - y
            ):
                raise ValueError(f"Invalid support in {name}")
            if not slide:
                inspect_tray(name, row, faces)
            previous_top = y + h
    if trundle:
        inspect_trundle(trundle)
    return count
