"""Draw exact floor cells and a recorded occupied-bed visit from open_ward_rounds output."""

import argparse
import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

PAPER = "#f7f5ee"
INK = "#18332f"
CELL = 36


def font(size, bold=False):
    for name in (
        "DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf",
        "segoeuib.ttf" if bold else "segoeui.ttf",
    ):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default(size=size)


def xy(point):
    return point["x"], point["y"]


def panel(draw, ward, left, width, capacity):
    draw.text((left, 92), f"{capacity} beds", font=font(27, True), fill=INK)
    draw.text(
        (left, 130),
        f"{ward['area']} room tiles  /  floor +{ward['level']}",
        font=font(18),
        fill="#46615b",
    )
    points = {xy(p) for p in ward["floor_cells"]}
    door = xy(ward["entrance"]["point"])
    all_tiles = points | {door}
    x0, y0 = map(min, zip(*all_tiles))
    x1, y1 = map(max, zip(*all_tiles))
    ox = left + (width - (x1 - x0 + 1) * CELL) // 2
    oy = 172 + (420 - (y1 - y0 + 1) * CELL) // 2

    def box(p):
        x, y = p
        u, v = ox + (x - x0) * CELL, oy + (y - y0) * CELL
        return u, v, u + CELL, v + CELL

    def center(p):
        x, y, _, _ = box(p)
        return x + CELL // 2, y + CELL // 2

    for p in sorted(points):
        draw.rectangle(box(p), fill="#ebe9df", outline="#d0d2c7")
    for p in sorted(points):
        x, y = p
        a, b, c, d = box(p)
        for other, endpoints in [
            ((x - 1, y), (a, b, a, d)),
            ((x + 1, y), (c, b, c, d)),
            ((x, y - 1), (a, b, c, b)),
            ((x, y + 1), (a, d, c, d)),
        ]:
            if other not in all_tiles:
                draw.line(endpoints, fill="#526860", width=3)
    a, b, c, d = box(door)
    draw.rounded_rectangle((a + 2, b + 2, c - 2, d - 2), radius=5, fill=INK)
    draw.text(center(door), "D", font=font(18, True), anchor="mm", fill=PAPER)
    for f in ward["fittings"]:
        if f["role"] not in {"Cot", "BedFoot"}:
            a, b, c, d = box(xy(f["point"]))
            draw.rounded_rectangle(
                (a + 6, b + 6, c - 6, d - 6),
                radius=3,
                fill="#c1b6a0",
                outline="#958b77",
            )
    for bed in ward["beds"]:
        head, foot = xy(bed["head"]), xy(bed["foot"])
        a, b, c, d = box(head)
        e, f, g, h = box(foot)
        outline = (min(a, e) + 3, min(b, f) + 3, max(c, g) - 3, max(d, h) - 3)
        draw.rounded_rectangle(
            outline, radius=6, fill="#7698a3", outline="#345963", width=2
        )
        x, y = center(head)
        hx, hy = foot[0] - head[0], foot[1] - head[1]
        dx, dy = (6, 12) if hx else (12, 6)
        cx, cy = x - hx * 3, y - hy * 3
        draw.rounded_rectangle(
            (cx - dx, cy - dy, cx + dx, cy + dy), radius=4, fill="#e6efe8"
        )
    visit = max(ward["occupied_bed_visits"].values(), key=lambda v: len(v["steps"]))
    path = [center(door)] + [center(xy(s)) for s in visit["steps"]]
    if len(path) > 1:
        draw.line(path, fill="#ae5e36", width=4, joint="curve")
    for v in ward["occupied_bed_visits"].values():
        x, y = center(xy(v["patient_at"]["point"]))
        draw.ellipse(
            (x - 5, y - 5, x + 5, y + 5), fill="#244e45", outline=PAPER, width=1
        )
    x, y = center(xy(visit["standing_at"]))
    draw.ellipse((x - 6, y - 6, x + 6, y + 6), fill="#b85e32", outline=PAPER, width=1)
    draw.text(
        (left, 610),
        f"{len(visit['steps'])} cardinal steps from hall door to visitor position",
        font=font(15),
        fill=INK,
    )


def plot(report, output):
    image = Image.new("RGB", (1160, 727), PAPER)
    draw = ImageDraw.Draw(image)
    draw.text((38, 22), "Reaching an occupied bedside", font=font(32, True), fill=INK)
    draw.text(
        (39, 62),
        f"Generated hospital, seed {report['seed']}   /   generator {report['version']}",
        font=font(17),
        fill="#46615b",
    )
    for left, n in [(40, 3), (603, 4)]:
        panel(draw, report["wards"][str(n)], left, 510, n)
    draw.line((40, 649, 1120, 649), fill="#cacbc1", width=2)
    draw.text((40, 667), "D   Hall door", font=font(17), fill=INK)
    for x, colour, label in [
        (196, "#244e45", "Patient's aisle position"),
        (468, "#b85e32", "Visitor and route"),
        (713, "#c1b6a0", "Other fitted furniture"),
    ]:
        draw.ellipse((x, 675, x + 11, 686), fill=colour)
        draw.text((x + 20, 667), label, font=font(17), fill=INK)
    draw.text(
        (40, 699),
        "Each patient was visited while resting. The path shown is the longest of those recorded visits in each room.",
        font=font(14),
        fill="#4f655e",
    )
    output.parent.mkdir(parents=True, exist_ok=True)
    image.save(output)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("report", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    plot(json.loads(args.report.read_text(encoding="utf-8")), args.output)
