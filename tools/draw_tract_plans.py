"""Draw a same-block pair from original Rust floor cells emitted by tract_frontages."""
import argparse
from collections import defaultdict
import csv
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

COLORS = {
    "Wall": "#36464d", "Door": "#d39735", "Opening": "#647787", "Circulation": "#e0d5bd",
    "Living": "#a7c9c6", "Kitchen": "#efa78d", "Bath": "#9abada", "Rest": "#d4b6d2",
    "Storage": "#b9ba9a", "Workshop": "#bcaf8d", "Retail": "#eda684", "Reading": "#a5cdb2",
    "Meeting": "#d4c0a5", "Staff": "#c5c1d8", "Service": "#c5c6b1",
}


def signature(cells, segment):
    variants = []
    for turn in range(8):
        coords = []
        for (x, y), (role, _) in cells.items():
            if turn & 1:
                x, y = y, x
            coords.append((-x if turn & 2 else x, -y if turn & 4 else y,
                           role if segment and role in {"Wall", "Door", "Opening"} else "floor"))
        ox, oy = min(x for x, _, _ in coords), min(y for _, y, _ in coords)
        variants.append(tuple(sorted((x - ox, y - oy, role) for x, y, role in coords)))
    return min(variants)


def read_pair(paths):
    blocks = defaultdict(lambda: defaultdict(lambda: defaultdict(dict)))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as source:
            for row in csv.DictReader(source):
                def num(key):
                    return int(row[key])
                site = num("seed"), num("settlement"), num("block")
                house = num("entry_x"), num("entry_y")
                blocks[site][house][num("level")][num("across"), num("depth")] = row["role"], row["stair"] == "true"
    eligible = []
    for key, houses in blocks.items():
        if len(houses) != 2:
            continue
        a, b = houses.values()
        if signature(a[0], False) == signature(b[0], False) and signature(a[0], True) != signature(b[0], True):
            eligible.append((-(int(1 in a) + int(1 in b)), key))
    if not eligible:
        raise ValueError("No same-block homes with equal shells and different grade structures in these seeds")
    _, site = min(eligible)
    return site, sorted(blocks[site].items())


def font(size, bold=False):
    names = (["arialbd.ttf", "DejaVuSans-Bold.ttf"] if bold else ["arial.ttf", "DejaVuSans.ttf"])
    for name in names:
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default(size=size)


def draw_pair(site, homes, output):
    levels = sorted(set().union(*(floors.keys() for _, floors in homes)))
    coords = [pt for _, floors in homes for cells in floors.values() for pt in cells]
    xmin, xmax = min(x for x, _ in coords), max(x for x, _ in coords)
    ymin, ymax = min(y for _, y in coords), max(y for _, y in coords)
    width, height = xmax - xmin + 1, ymax - ymin + 1
    unit = min(20, 405 // width, 360 // height)
    row_size = height * unit + 73
    paper = "#faf7ef"
    image = Image.new("RGB", (1140, 252 + row_size * len(levels)), paper)
    d = ImageDraw.Draw(image)
    def label(x, y, message, size=18, bold=False, color="#263a3d"):
        d.text((x, y), message, font=font(size, bold), fill=color)
    seed, settlement, block = site
    label(40, 22, "Two neighboring houses, one footprint", 38, True)
    label(42, 77, f"Original Bevy sandbox   /   seed {seed}   /   settlement {settlement}   /   block {block}", 21)
    label(42, 111, "Actual generated floor cells. The front entrance faces the bottom of each plan. One square is one metre.", 17)
    for col, (entry, floors) in enumerate(homes):
        left = 85 + col * 560
        label(left, 159, f"House {'AB'[col]}     ({entry[0]}, {entry[1]})", 22, True)
        for row, level in enumerate(levels):
            y0 = 225 + row * row_size
            label(left, y0 - 28, "Ground floor" if level == 0 else f"Level {level}", 17)
            if level not in floors:
                label(left, y0 + 20, "Single-storey house", 17)
                continue
            for (x, y), (role, stair) in floors[level].items():
                a, b = left + (x - xmin) * unit, y0 + (ymax - y) * unit
                d.rectangle((a, b, a + unit - 1, b + unit - 1), fill=COLORS[role], outline=paper)
                if stair:
                    d.line((a+3, b+unit-4, a+unit-4, b+3), fill="#32424c", width=2)
    roles = {role for _, floors in homes for cells in floors.values() for role, _ in cells.values()}
    x, y = 42, image.height - 44
    for role in [r for r in COLORS if r in roles] + ["Stairs"]:
        if role == "Stairs":
            d.line((x, y+15, x+14, y+1), fill="#32424c", width=2)
        else:
            d.rectangle((x, y+2, x+15, y+17), fill=COLORS[role])
        title = {"Rest": "Bedroom", "Bath": "Bath", "Opening": "Floor opening"}.get(role, role)
        label(x+22, y, title, 15)
        x += 41 + int(d.textlength(title, font=font(15)))
    image.save(output)
    print(f"seed={seed} settlement={settlement} block={block} entries={[entry for entry, _ in homes]} levels={levels}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cells", nargs="+", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    draw_pair(*read_pair(args.cells), args.output)
