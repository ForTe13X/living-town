"""Compose a two-building architecture plate from original floor exports and native Bevy stills."""

import argparse
import csv
import json
from collections import deque
from pathlib import Path

import matplotlib
from PIL import Image, ImageDraw, ImageFont, ImageOps

PAPER = "#f5f1e8"
INK = "#243a3b"
MUTED = "#4a605c"
ACCENT = "#197668"
GATE = "#d89443"
FLOOR = {
    "Wall": "#44514d",
    "Door": "#fbf2d9",
    "Rest": "#cbcbd5",
    "Bath": "#b2d0d4",
    "Living": "#ded3bc",
    "Kitchen": "#e4c5a0",
    "Circulation": "#84b7a2",
    "Opening": "#e2dfd7",
}
FONTS = Path(matplotlib.get_data_path()) / "fonts/ttf"


def font(size, face="sans"):
    return ImageFont.truetype(
        str(
            FONTS
            / {
                "serif": "DejaVuSerif.ttf",
                "sans": "DejaVuSans.ttf",
                "bold": "DejaVuSans-Bold.ttf",
            }[face]
        ),
        size,
    )


def native_images(directory):
    data = json.loads((directory / "shop-flat-tour.json").read_text(encoding="utf8"))
    if data["version"] != 38 or len(data["threeHomes"]["privateDoors"]) != 3:
        raise ValueError("Expected a native three-home tour")
    return data


def plan_for(export, tour):
    site = tour["business"]["x"], tour["business"]["y"]
    rows = {}
    with export.open(encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            if (int(r["shop_x"]), int(r["shop_y"])) != site or int(r["level"]) != 1:
                continue
            p = int(r["x"]), int(r["y"])
            if p in rows:
                raise ValueError("Repeated upper cell at the selected site")
            r["marks"] = set(r["marks"].split("|"))
            rows[p] = r
    if not rows:
        raise ValueError("The tour address is absent from the floor export")

    def point(key):
        return key["point"]["x"], key["point"]["y"]

    doors = list(map(point, tour["threeHomes"]["privateDoors"]))
    landing = point(tour["upper"])
    gate = tour["threeHomes"]["commonDoor"]
    public_gate = point(gate) if gate else None
    if any(rows[p]["kind"] != "Door" for p in doors):
        raise ValueError("Native private entrances disagree with the exported floor")
    if public_gate is not None and "common_gate" not in rows[public_gate]["marks"]:
        raise ValueError("Native hall gate disagrees with the floor")
    public = {
        p
        for p, r in rows.items()
        if r["kind"] == "Circulation" and r["marks"] & {"common_hall", "exterior"}
    }
    if public_gate:
        public.add(public_gate)
    routes = []
    previous = {landing: None}
    queue = deque([landing])
    while queue:
        x, y = queue.popleft()
        for p in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]:
            if p in public and p not in previous:
                queue.append(p)
                previous[p] = (x, y)
    for door, approach in zip(
        doors, tour["threeHomes"]["publicApproaches"], strict=True
    ):
        p = (approach["x"], approach["y"])
        path = [door]
        while p is not None:
            path.append(p)
            p = previous[p]
        routes.append(path[::-1])
    return rows, doors, public_gate, landing, routes


def draw_plan(canvas, box, plan, cell_size):
    rows, doors, gate, landing, routes = plan
    d = ImageDraw.Draw(canvas)
    x0, y0, x1, y1 = box
    xs = [p[0] for p in rows]
    ys = [p[1] for p in rows]
    sign_x = 1 if doors[-1][0] > doors[0][0] else -1
    sign_y = int(next(iter(rows.values()))["facing"])

    def project(x, y):
        return (
            (x0 + x1) / 2 + sign_x * (x - (min(xs) + max(xs)) / 2) * cell_size,
            (y0 + y1) / 2 + sign_y * (y - (min(ys) + max(ys)) / 2) * cell_size,
        )

    z = cell_size / 2
    for (x, y), r in rows.items():
        cx, cy = project(x, y)
        color = FLOOR[r["kind"]]
        if "exterior" in r["marks"] and r["kind"] == "Circulation":
            color = "#b2d3bf"
        d.rectangle((cx - z, cy - z, cx + z, cy + z), fill=color)
    # Window slots are physical edges between a supported hall tile and exterior air.
    for (x, y), r in rows.items():
        cx, cy = project(x, y)
        for mark, dx, dy in (
            ("window_n", 0, -1),
            ("window_e", 1, 0),
            ("window_s", 0, 1),
            ("window_w", -1, 0),
        ):
            if mark in r["marks"]:
                mx, my = cx + sign_x * dx * z, cy + sign_y * dy * z
                d.line(
                    (
                        mx - abs(dy) * z,
                        my - abs(dx) * z,
                        mx + abs(dy) * z,
                        my + abs(dx) * z,
                    ),
                    fill="#407f94",
                    width=max(2, cell_size // 5),
                )
    for path in routes:
        d.line(
            [project(*p) for p in path],
            fill=ACCENT,
            width=max(2, cell_size // 5),
            joint="curve",
        )
    for i, p in enumerate(doors):
        cx, cy = project(*p)
        rad = cell_size * 0.69
        d.ellipse(
            (cx - rad, cy - rad, cx + rad, cy + rad), fill=GATE, outline=PAPER, width=1
        )
        d.text(
            (cx, cy),
            chr(65 + i),
            font=font(max(11, int(cell_size * 0.82)), "bold"),
            anchor="mm",
            fill=INK,
        )
    cx, cy = project(*landing)
    d.ellipse((cx - 4, cy - 4, cx + 4, cy + 4), fill=PAPER, outline=ACCENT, width=2)
    if gate:
        cx, cy = project(*gate)
        d.rectangle((cx - 4, cy - 4, cx + 4, cy + 4), fill=PAPER, outline=INK, width=2)


def bedroom_counts(plan):
    rows, doors, gate, _, _ = plan
    public = {
        p for p, r in rows.items() if r["kind"] in {"Circulation", "Opening", "Wall"}
    }
    public.update(doors)
    if gate:
        public.add(gate)
    result = []
    for door in doors:
        interior = {door}
        queue = deque([door])
        while queue:
            x, y = queue.popleft()
            for p in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]:
                if p in rows and p not in public and p not in interior:
                    interior.add(p)
                    queue.append(p)
        beds = {p for p in interior if rows[p]["kind"] == "Rest"}
        count = 0
        while beds:
            queue = deque([beds.pop()])
            count += 1
            while queue:
                x, y = queue.popleft()
                for p in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]:
                    if p in beds:
                        beds.remove(p)
                        queue.append(p)
        result.append(count)
    return result


def plate(export, direct, hall, output):
    canvas = Image.new("RGB", (2000, 1410), PAPER)
    d = ImageDraw.Draw(canvas)
    d.text((68, 41), "Three homes above a shop", font=font(70, "serif"), fill=INK)
    d.text(
        (71, 142),
        "The private front doors can open onto an outdoor gallery or an enclosed common hall.",
        font=font(28),
        fill=MUTED,
    )
    d.line((72, 209, 1928, 209), fill="#adb5a6", width=2)
    columns = [
        (
            direct,
            "Exterior gallery",
            "05c-three-entrances.png",
            "The stair lands directly on the shared deck.",
        ),
        (
            hall,
            "Common hall",
            "05b-common-hall.png",
            "A door at the landing leads to a windowed hall.",
        ),
    ]
    for i, (folder, title, shot, caption) in enumerate(columns):
        x = 72 + i * 954
        width = 900
        tour = native_images(folder)
        p = plan_for(export, tour)
        d.text((x, 239), title, font=font(41, "bold"), fill=INK)
        d.text((x, 303), caption, font=font(24), fill=MUTED)
        with Image.open(folder / shot) as im:
            frame = ImageOps.fit(
                im.convert("RGB"),
                (width, 485),
                method=Image.Resampling.LANCZOS,
                centering=(0.5, 0.48),
            )
        canvas.paste(frame, (x, 362))
        draw_plan(canvas, (x + 12, 872, x + width - 12, 1215), p, 17)
        d.line((x, 1243, x + width, 1243), fill="#bdc3b7", width=1)
        tag = "      ".join(
            f"Flat {name}   {n} bedroom{'' if n == 1 else 's'}"
            for name, n in zip("ABC", bedroom_counts(p), strict=True)
        )
        d.text((x, 1257), tag, font=font(20), fill=MUTED)
    d.line((72, 1321, 109, 1321), fill=ACCENT, width=5)
    d.text((123, 1306), "Shared route", font=font(20), fill=INK)
    d.ellipse((323, 1310, 346, 1333), fill=GATE)
    d.text((361, 1306), "Private entrance", font=font(20), fill=INK)
    d.rectangle((617, 1314, 632, 1329), fill=PAPER, outline=INK, width=2)
    d.text((649, 1306), "Shared entrance", font=font(20), fill=INK)
    d.line((916, 1321, 951, 1321), fill="#407f94", width=4)
    d.text((967, 1306), "Hall window", font=font(20), fill=INK)
    d.text(
        (1929, 1306),
        "Native Bevy views and generated floor plans",
        font=font(20),
        fill=MUTED,
        anchor="ra",
    )
    for x, kind, label in (
        (72, "Living", "Living room"),
        (323, "Kitchen", "Kitchen"),
        (617, "Rest", "Bedroom"),
        (916, "Bath", "Bathroom"),
    ):
        d.rectangle((x, 1363, x + 24, 1380), fill=FLOOR[kind], outline=MUTED)
        d.text((x + 38, 1358), label, font=font(20), fill=INK)
    d.line((1699, 1372, 1784, 1372), fill=INK, width=3)
    for x in (1699, 1784):
        d.line((x, 1367, x, 1377), fill=INK, width=2)
    d.text((1801, 1358), "5 m", font=font(20), fill=INK)
    canvas.save(output, quality=94, subsampling=0, optimize=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("floor_export", type=Path)
    cli.add_argument("direct_tour", type=Path)
    cli.add_argument("hall_tour", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    plate(args.floor_export, args.direct_tour, args.hall_tour, args.output)
