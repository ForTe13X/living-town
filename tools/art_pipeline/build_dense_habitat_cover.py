"""Build original layered ground cover for the signed v210 habitat layer.

Uses the v135 packed format and branching primitives. New grass, straw, fern
and sedge recipes model basal rosettes and a distinct upper growth layer.
The game chooses an existing detail tier at each signed metre root.
"""

import argparse
from math import cos, hypot, pi, sin, sqrt, tau
from pathlib import Path
from random import Random
from struct import pack, unpack_from

from build_habitat_cover import (
    KINDS, LODS, ROOT, TURN, VARIANTS, Plant, add, axis, blade_colours, mix,
    scale, sweep, tint,
)


GEOMETRY = ROOT / "assets/kits/geometry"
OLD = GEOMETRY / "habitat-cover-v135.bin"
FAMILIES = {
    "Bunchgrass": ((.094, .147, .043), (.190, .298, .103), (.351, .425, .171)),
    "Straw": ((.160, .125, .057), (.297, .243, .109), (.486, .408, .217)),
    "Sedge": ((.065, .134, .055), (.149, .291, .103), (.294, .386, .168)),
}


def grasses(rng, family, variant, near):
    plant = Plant()
    shades = FAMILIES[family]
    dry = family == "Straw"
    wet = family == "Sedge"
    phase = variant * 1.76
    basal = (11 if near else 6) if wet else (12 if near else 8)
    for i in range(basal):
        yaw = phase + i * TURN + rng.uniform(-.19, .19)
        root = scale(axis(yaw + rng.uniform(-.8, .8)), rng.uniform(.028, .108))
        reach = rng.uniform(.204, .290)
        rise = rng.uniform(.025, .066) if dry else rng.uniform(.053, .118)
        shades_low = blade_colours(*shades, shift=rng.uniform(.81, 1.11))
        width = rng.uniform(.029, .047) if dry else rng.uniform(.033, .054)
        sweep(plant, root, yaw, reach, rise, width, shades_low, False, rng.uniform(.47, .80))

    runners = (13 if near else 9) if wet else (12 if near else 8)
    if dry:
        runners -= 2
    for i in range(runners):
        yaw = phase + i * TURN + rng.uniform(-.19, .19)
        if variant == 2:
            yaw = phase + .92 * sin(yaw)
        root = scale(axis(yaw + rng.uniform(-.48, .48)), rng.uniform(.023, .092))
        reach = rng.uniform(.156, .300)
        if dry:
            height = rng.uniform(.080, .177)
        elif wet:
            height = rng.uniform(.187, .408)
        else:
            height = rng.uniform(.138, .324)
        width = rng.uniform(.012, .024) if wet or dry else rng.uniform(.019, .032)
        shades_up = blade_colours(*shades, shift=rng.uniform(.86, 1.13))
        sweep(plant, root, yaw, reach, height, width, shades_up, near, rng.uniform(.11, .37))
    return plant


def ferns(rng, variant, near):
    plant = Plant()
    shade = (.075, .153, .050)
    body = [(.128, .307, .076), (.173, .334, .104), (.101, .272, .090)][variant]
    tip = [(.263, .401, .124), (.320, .424, .142), (.221, .363, .129)][variant]
    count = [7, 7, 6][variant] if near else [5, 5, 5][variant]
    for i in range(count):
        yaw = variant * .82 + i * tau / count + rng.uniform(-.18, .18)
        forward = axis(yaw)
        across = axis(yaw + pi / 2)
        outer = i % 3 != 0
        reach = rng.uniform(.258, .359) if outer else rng.uniform(.206, .283)
        rise = rng.uniform(.143, .246) if outer else rng.uniform(.272, .420)
        root = scale(forward, rng.uniform(.007, .037))
        tone = rng.uniform(.83, 1.11)

        def spine(t):
            vertical = rise * (1.94 * t - (1.18 if outer else .96) * t * t)
            along = reach * t * (.64 + .36 * t)
            return add(add(root, scale(forward, along)), (0, vertical, 0))

        supports = [0., .34, .67, 1.] if near else [0., .53, 1.]
        plant.ribbon(
            [spine(t) for t in supports], [.010 * (1.0 - t) for t in supports], across,
            [tint(mix(shade, tip, t), tone) for t in supports],
        )

        lobes = [.23, .36, .48, .61, .73, .84] if near else [.29, .50, .71, .86]
        for t in lobes:
            for side in [-1., 1.]:
                strength = (.072 + .018 * variant) * (1.18 - .85 * t)
                at = spine(t)
                wings = add(scale(across, side * strength), scale(forward, strength * .62))
                end = add(add(at, wings), (0., .009 * (1.0 - t), 0.))
                shoulder = add(add(at, scale(wings, .46)), scale(forward, -strength * .52))
                crest = tint(mix(body, tip, t), tone)
                plant.face((at, shoulder, end), (tint(shade, tone), tint(crest, .92), crest))
                if near:
                    upper = add(add(at, scale(wings, .44)), scale(forward, strength * .63))
                    plant.face((at, end, upper), (tint(shade, tone), crest, tint(crest, 1.08)))
    return plant


def encode(plant):
    count = len(plant.vertices) // 3
    assert 0 < count < 240
    assert min(point[1] for point, _, _ in plant.vertices) == 0
    assert all(
        0 <= point[1] <= 520 and hypot(point[0], point[2]) <= 431
        for point, _, _ in plant.vertices
    )
    return pack("<H", count) + b"".join(
        pack("<3h3b3B", *point, *normal, *colour) for point, normal, colour in plant.vertices
    )


def records(data):
    assert data[:8] == b"HC35\x07\x03\x02\x0c"
    cursor = 8
    result = []
    for _ in range(len(KINDS) * VARIANTS * LODS):
        count = unpack_from("<H", data, cursor)[0]
        end = cursor + 2 + count * 3 * 12
        result.append(data[cursor:end])
        cursor = end
    assert cursor == len(data)
    return result


def broaden_rush(record):
    output = bytearray(record[:2])
    for i in range(2, len(record), 12):
        x, y, z, nx, ny, nz, r, g, b = unpack_from("<3h3b3B", record, i)
        x, z = round(x * 1.44), round(z * 1.44)
        normal = (nx / 1.44, ny, nz / 1.44)
        inv = 127.0 / sqrt(sum(c * c for c in normal))
        assert hypot(x, z) <= 431
        output.extend(pack("<3h3b3B", x, y, z, *(round(c * inv) for c in normal), r, g, b))
    return bytes(output)


def build(legacy):
    result = bytearray(legacy[:8])
    previous = records(legacy)
    for name_index, (name, _, _) in enumerate(KINDS):
        pairs = []
        for variant in range(VARIANTS):
            pair = []
            for lod in range(LODS):
                index = (name_index * VARIANTS + variant) * LODS + lod
                rng = Random(0x210C0 + 127 * name_index + 3821 * variant)
                if name in FAMILIES:
                    form = encode(grasses(rng, name, variant, near=lod == 0))
                elif name == "Fern":
                    form = encode(ferns(rng, variant, near=lod == 0))
                elif name == "Rush":
                    form = broaden_rush(previous[index])
                else:
                    form = previous[index]
                pair.append(unpack_from("<H", form)[0])
                result.extend(form)
            assert pair[0] > pair[1]
            pairs.append(pair)
        print(name, pairs)
    return bytes(result)


def render(record, view, width, step):
    from PIL import Image, ImageDraw

    picture = Image.new("RGB", (width, width), "#584838")
    mask = Image.new("1", (width, width))
    shaded = ImageDraw.Draw(picture)
    silhouette = ImageDraw.Draw(mask)
    co, si = cos(view), sin(view)
    triangles = []
    for base in range(2, len(record), 36):
        points, depth, tones = [], [], []
        for vertex in range(3):
            x, y, z, nx, ny, nz, r, g, b = unpack_from("<3h3b3B", record, base + 12 * vertex)
            x, y, z = x / 1000 * step, y / 1000, z / 1000 * step
            lateral = co * x - si * z
            away = si * x + co * z
            points.append((round(width * .5 + lateral * 46), round(width * .60 + (away * .63 - y * .77) * 46)))
            depth.append(away * .77 + y * .63)
            illumination = .72 + .28 * max(0, (-.36 * nx + .83 * ny + .38 * nz) / 127)
            tones.append(tuple(round(255 * ((channel / 255) * illumination)**(1 / 2.2)) for channel in (r, g, b)))
        rgb = tuple(sum(t[k] for t in tones) // 3 for k in range(3))
        triangles.append((sum(depth), points, rgb))
    for _, points, rgb in sorted(triangles):
        shaded.polygon(points, fill=rgb)
        silhouette.polygon(points, fill=255)
    return picture, mask.convert("L").histogram()[255]


def swatches(old, new, output):
    from PIL import Image, ImageDraw

    previous, candidate = records(old), records(new)
    selected = [(i, name) for i, (name, _, _) in enumerate(KINDS) if name in FAMILIES or name == "Fern"]
    width = 100
    sheet = Image.new("RGB", (width * 6 + 32, 4 * (width + 27) + 52), "#242b29")
    draw = ImageDraw.Draw(sheet)
    draw.text((12, 10), "Ground cover at 46 pixels per metre | v209 / v210 within each pair", fill="#f0e9d9")
    for row, (index, name) in enumerate(selected):
        top = 36 + row * (width + 27)
        draw.text((12, top), f"{name}   Near old / new  |  light old / new  |  light old / new rotated", fill="#d9e4d5")
        for col, (lod, angle) in enumerate([(0, .74), (1, .74), (1, 1.42)]):
            form = (index * VARIANTS + 1) * LODS + lod
            for version, catalog, horizontal in [(0, previous, 1.44), (1, candidate, 1.0)]:
                pic, _ = render(catalog[form], angle, width, horizontal)
                sheet.paste(pic, (12 + (2 * col + version) * width, top + 19))
        for lod in range(2):
            before = after = 0
            for variant in range(VARIANTS):
                form = (index * VARIANTS + variant) * LODS + lod
                for yaw in (i * tau / 16 for i in range(16)):
                    _, pixels = render(previous[form], yaw, width, 1.44)
                    before += pixels
                    _, pixels = render(candidate[form], yaw, width, 1.0)
                    after += pixels
            print(name, "Near" if lod == 0 else "light", "mean pixels", round(before / 48, 1), "->", round(after / 48, 1))
    output.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=GEOMETRY / "habitat-cover-v210.bin")
    parser.add_argument("--preview", type=Path)
    args = parser.parse_args()
    old = OLD.read_bytes()
    new = build(old)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_bytes(new)
    if args.preview:
        swatches(old, new, args.preview)


if __name__ == "__main__":
    main()
