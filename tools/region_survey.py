"""Generate a local atlas and numeric survey with Pillow.

From the workspace root, run `py tools/region_survey.py --seed 731`.
"""

import argparse
from collections import Counter
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import sys

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import DEFAULT_CAPTURE_TIMEOUT_S, run_bounded

from PIL import Image, ImageDraw, ImageFont


LAND_USE = (
    ("Cropland", "#DDC38F"),
    ("Pasture", "#B1BA87"),
    ("Woodland", "#779171"),
    ("Wetland", "#A5C4AA"),
    ("Water", "#609AB3"),
    ("Urban", "#B86B54"),
    ("Suburban", "#D69273"),
    ("Town", "#C58161"),
    ("Village", "#AD8B66"),
)
ROAD_INK = {
    "local": ("#826A49", 1),
    "collector": ("#7F4F3D", 2),
    "highway": ("#FEF0C6", 2),
}
SITE_SYMBOLS = {
    "village": ("Village", 2, "#515A49"),
    "town": ("Town", 3, "#66503F"),
    "regional": ("Regional center", 5, "#8A4838"),
    "metro": ("Metro", 8, "#6C3029"),
}
PAPER = "#F8F5ED"
INK = "#182D28"
MUTED = "#465F54"
RULE = "#CECFC1"
RIVER = "#4C8DAA"


@dataclass(frozen=True)
class Survey:
    seed: int
    min_x: int
    min_y: int
    width: int
    height: int
    step: int
    low: int
    high: int
    build_us: int
    query_us: int
    cover: list[str]
    sites: list[tuple[str, int, int]]
    rivers: list[tuple[int, int, int, int, int]]
    roads: list[tuple[str, list[tuple[int, int]]]]
    county: tuple[int, int, int]
    lakes: list[tuple[int, int, int]]
    projection: tuple[int, int] | None
    surfaces: dict[str, int]


def survey_atlas(root, seed, step, projected=False):
    env = os.environ.copy()
    toolchains = root.parent / ".toolchains"
    bin_dir = toolchains / "cargo" / "bin"
    cargo = bin_dir / "cargo.exe"
    if cargo.is_file():
        env["CARGO_HOME"] = str(toolchains / "cargo")
        env["RUSTUP_HOME"] = str(toolchains / "rustup")
        env["PATH"] = str(bin_dir) + os.pathsep + env.get("PATH", "")
    else:
        cargo = "cargo"
    command = [str(cargo), "run", "--quiet", "--locked", "-p", "worldgen",
               "--example", "region_survey"]
    if projected:
        command.append("--release")
    command.extend(["--", str(seed), str(step)])
    if projected:
        command.append("--projected")
    output = run_bounded(
        command,
        timeout_s=DEFAULT_CAPTURE_TIMEOUT_S,
        cwd=root, env=env, capture_output=True, text=True,
    )
    if output.returncode:
        raise SystemExit(output.stderr.strip() or f"Atlas survey failed with code {output.returncode}")
    lines = iter(output.stdout.splitlines())
    record, *header = next(lines).split("\t")
    if record != "atlas":
        raise ValueError("Missing atlas header")
    seed, min_x, min_y, width, height, step, low, high, build_us, query_us = map(int, header)
    cover, sites, rivers, roads, lakes = [], [], [], [], []
    county = None
    projection = None
    surfaces = {}
    for line in lines:
        record, *fields = line.split("\t")
        match record:
            case "cover":
                cover.append(fields[0])
            case "site":
                _, tier, x, y, _ = fields
                sites.append((tier, int(x), int(y)))
            case "river":
                rivers.append(tuple(map(int, fields)))
            case "road":
                road_class, _, _, *points = fields
                roads.append((road_class, [tuple(map(int, point.split(","))) for point in points]))
            case "county":
                county = tuple(map(int, fields))
            case "lake":
                lakes.append(tuple(map(int, fields)))
            case "projection":
                version, elapsed = map(int, fields)
                projection = version, elapsed
            case "surface":
                surface, count = fields
                surfaces[surface] = int(count)
            case _:
                raise ValueError(f"Unexpected atlas record {record!r}")
    if len(cover) != height // step or any(len(row) != width // step for row in cover):
        raise ValueError("Incomplete land-use raster")
    if county is None:
        raise ValueError("Missing county road inventory")
    if projected and (projection is None or sum(surfaces.values()) != width // step * (height // step)):
        raise ValueError("Incomplete world surface projection")
    return Survey(seed, min_x, min_y, width, height, step, low, high, build_us, query_us,
                  cover, sites, rivers, roads, county, lakes, projection, surfaces)


def distance(a, b):
    # The atlas measures every segment in whole metres.
    return math.isqrt((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2)


def summarize(survey):
    cover_counts = Counter("".join(survey.cover))
    total = sum(cover_counts.values())
    sites = Counter(tier for tier, _, _ in survey.sites)
    road_metres = Counter()
    road_links = Counter()
    for road_class, points in survey.roads:
        road_links[road_class] += 1
        road_metres[road_class] += sum(distance(a, b) for a, b in zip(points, points[1:]))
    result = {
        "schema_version": 1,
        "seed": survey.seed,
        "bounds_m": {
            "min_inclusive": [survey.min_x, survey.min_y],
            "max_exclusive": [survey.min_x + survey.width, survey.min_y + survey.height],
        },
        "area_km2": survey.width * survey.height / 1_000_000,
        "lakes": [
            {"id": lake_id, "area_km2": area / 1_000_000, "surface_elevation_m": elevation}
            for lake_id, area, elevation in survey.lakes
        ],
        "one_metre_tile_slots": survey.width * survey.height,
        "land_use_survey": {
            "method": "One center per equal-area square over the full region, including water",
            "step_m": survey.step,
            "columns": survey.width // survey.step,
            "rows": survey.height // survey.step,
            "samples": total,
            "elevation_range_m": [survey.low, survey.high],
            "classes": {
                name.lower(): {"samples": cover_counts[str(i)],
                               "share_pct": round(100 * cover_counts[str(i)] / total, 6)}
                for i, (name, _) in enumerate(LAND_USE)
            },
        },
        "settlements": {tier: sites[tier] for tier in SITE_SYMBOLS},
        "regional_road_backbone": {
            "scope": "Inter-settlement links generated by the regional atlas",
            "links": len(survey.roads),
            "length_m": sum(road_metres.values()),
            "by_class": {kind: {"links": road_links[kind], "length_m": road_metres[kind]}
                         for kind in ROAD_INK},
        },
        "county_road_grid": {
            "scope": "Vector inventory before shared alignments and town street overlays",
            "segments": survey.county[0],
            "length_m": survey.county[1],
        },
        "watercourses": {
            "segments": len(survey.rivers),
            "length_m": sum(distance((x0, y0), (x1, y1))
                            for x0, y0, x1, y1, _ in survey.rivers),
        },
        "timing_single_run_us": {"atlas_build": survey.build_us, "sample_queries": survey.query_us,
                                 "county_inventory": survey.county[2]},
    }
    if survey.projection is not None:
        version, query_us = survey.projection
        result["projected_surface_survey"] = {
            "generator_version": version,
            "method": "One seeded tile per equal-area square on the materialized world",
            "step_m": survey.step,
            "samples": total,
            "query_us": query_us,
            "classes": {
                name: {
                    "samples": count, "share_pct": round(100 * count / total, 6),
                    "area_km2": count * survey.step**2 / 1_000_000,
                }
                for name, count in sorted(survey.surfaces.items())
            },
        }
    return result


def font(size, bold=False):
    fonts = Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts"
    names = (
        [fonts / "segoeuib.ttf", "DejaVuSans-Bold.ttf"] if bold
        else [fonts / "segoeui.ttf", "DejaVuSans.ttf"]
    )
    for name in names:
        try:
            return ImageFont.truetype(str(name), size)
        except OSError:
            pass
    return ImageFont.load_default(size=size)


def atlas_raster(survey):
    """Draw the same survey raster that backs the area fractions."""
    width = 552
    height = round(width * survey.height / survey.width)
    land = Image.frombytes(
        "P", (survey.width // survey.step, survey.height // survey.step),
        bytes(int(digit) for row in survey.cover for digit in row),
    )
    land.putpalette([int(color[i:i + 2], 16) for _, color in LAND_USE for i in (1, 3, 5)])
    raster = land.convert("RGB").resize((width, height), Image.Resampling.NEAREST)
    draw = ImageDraw.Draw(raster)

    def xy(x, y):
        return ((x - survey.min_x) * width / survey.width,
                (y - survey.min_y) * height / survey.height)

    for from_x, from_y, to_x, to_y, metres in survey.rivers:
        draw.line([xy(from_x, from_y), xy(to_x, to_y)], fill=RIVER,
                  width=max(1, round(metres * width / survey.width + 0.7)))
    for road_class, (color, weight) in ROAD_INK.items():
        for kind, points in survey.roads:
            if road_class != kind:
                continue
            path = [xy(x, y) for x, y in points]
            if kind == "highway":
                draw.line(path, fill="#734A36", width=4, joint="curve")
            draw.line(path, fill=color, width=weight, joint="curve")
    for tier, (_, radius, color) in SITE_SYMBOLS.items():
        for site_tier, x, y in survey.sites:
            if tier == site_tier:
                marker(draw, xy(x, y), radius, color)
    for tier, x, y in survey.sites:
        if tier == "metro":
            left, top = xy(x, y)
            at = (left + 15, top - 2) if left < width - 93 else (left - 15, top - 2)
            draw.text(at, "METRO", anchor="lm" if at[0] > left else "rm", font=font(17, True),
                      fill=INK, stroke_width=2, stroke_fill=PAPER)
    return raster


def marker(draw, point, radius, color):
    x, y = point
    draw.ellipse((x - radius, y - radius, x + radius, y + radius),
                 fill=color, outline=PAPER if radius >= 3 else None, width=1)


def render(survey, summary, target):
    image = Image.new("RGB", (1560, 1740), PAPER)
    draw = ImageDraw.Draw(image)
    body, minor, label = font(24), font(20), font(18, True)
    headline = font(58, True)
    section = font(29, True)
    number = font(48, True)
    panel_x, panel_right = 740, 1448

    draw.text((110, 37), "SURVIVAL LAB", font=label, fill=MUTED)
    draw.text((108, 64), "Regional atlas", font=headline, fill=INK)
    draw.text((panel_right, 79), f"SEED {survey.seed:,}", font=body, fill=INK, anchor="ra")
    draw.line((110, 149, panel_right, 149), fill=RULE, width=2)

    raster = atlas_raster(survey)
    x, y = 112, 186
    end_x, end_y = x + raster.width, y + raster.height
    image.paste(raster, (x, y))
    draw.rectangle((x, y, end_x, end_y), outline=INK, width=1)
    draw.rectangle((x + 9, y + 10, x + 50, y + 76), fill=PAPER)
    draw.text((x + 30, y + 14), "N", font=label, fill=INK, anchor="mt")
    draw.line((x + 30, y + 41, x + 30, y + 65), fill=INK, width=2)
    draw.polygon(((x + 30, y + 36), (x + 25, y + 45), (x + 35, y + 45)), fill=INK)
    for km in range(100, survey.height // 1000, 100):
        position = y + km * raster.height * 1000 / survey.height
        draw.line((x - 9, position, x, position), fill=INK)
        draw.text((x - 16, position), str(km), font=minor, fill=MUTED, anchor="rm")

    scale_x, scale_y = x + 1, end_y + 27
    bar_width = round(50_000 * raster.width / survey.width)
    draw.line((scale_x, scale_y, scale_x + bar_width, scale_y), fill=INK, width=3)
    for dx, string in [(0, "0"), (bar_width, "50 km")]:
        draw.line((scale_x + dx, scale_y - 5, scale_x + dx, scale_y + 7), fill=INK, width=2)
        draw.text((scale_x + dx, scale_y + 11), string, font=minor, fill=INK)
    draw.text((end_x, scale_y + 11), "Distance south in km", font=minor, fill=MUTED, anchor="ra")

    draw.text((panel_x, y), "REGIONAL EXTENT", font=label, fill=MUTED)
    draw.text((panel_x, y + 30), f"{summary['area_km2']:,.0f} km²", font=number, fill=INK)
    draw.text((panel_x, y + 93), f"{survey.width // 1000} km east–west  ·  "
              f"{survey.height // 1000} km north–south", font=body, fill=MUTED)
    draw.line((panel_x, 334, panel_right, 334), fill=RULE)

    draw.text((panel_x, 362), "Land use", font=section, fill=INK)
    total = summary["land_use_survey"]["samples"]
    draw.text((panel_x, 410), f"{total:,} equal-area samples at {survey.step:,} m spacing",
              font=minor, fill=MUTED)
    bar_x = panel_x
    classes = summary["land_use_survey"]["classes"]
    for name, color in LAND_USE:
        next_x = bar_x + (panel_right - panel_x) * classes[name.lower()]["samples"] / total
        if next_x - bar_x >= 1:
            draw.rectangle((round(bar_x), 451, round(next_x) - 1, 479), fill=color)
        bar_x = next_x
    for i, (name, color) in enumerate(LAND_USE):
        row = 506 + i * 37
        draw.rectangle((panel_x + 1, row + 2, panel_x + 19, row + 20), fill=color)
        draw.text((panel_x + 36, row - 3), name, font=body, fill=INK)
        share = classes[name.lower()]["share_pct"]
        draw.text((panel_right, row - 3), f"{share:.2f}%", font=body, fill=INK, anchor="ra")
    draw.line((panel_x, 850, panel_right, 850), fill=RULE)

    draw.text((panel_x, 877), "Settlements", font=section, fill=INK)
    draw.text((panel_right, 878), f"{sum(summary['settlements'].values()):,} centers",
              font=body, fill=MUTED, anchor="ra")
    names = list(reversed(SITE_SYMBOLS))
    for i, tier in enumerate(names):
        text_x = panel_x + (i % 2) * 365
        row = 934 + i // 2 * 49
        name, radius, color = SITE_SYMBOLS[tier]
        marker(draw, (text_x + 8, row + 13), radius, color)
        draw.text((text_x + 28, row), f"{name}  {summary['settlements'][tier]:,}",
                  font=body, fill=INK)
    draw.line((panel_x, 1037, panel_right, 1037), fill=RULE)

    draw.text((panel_x, 1065), "Roads and watercourses", font=section, fill=INK)
    road_km = summary["regional_road_backbone"]["length_m"] / 1000
    water_km = summary["watercourses"]["length_m"] / 1000
    draw.text((panel_x, 1115), f"{road_km:,.0f} km", font=font(37, True), fill=INK)
    draw.text((panel_x + 365, 1115), f"{water_km:,.0f} km", font=font(37, True), fill=INK)
    draw.text((panel_x, 1162), "Regional road backbone", font=minor, fill=MUTED)
    draw.text((panel_x + 365, 1162), "River segments", font=minor, fill=MUTED)
    for i, (name, (color, weight)) in enumerate(reversed(ROAD_INK.items())):
        row = 1211 + i * 37
        if name == "highway":
            draw.line((panel_x, row + 13, panel_x + 46, row + 13), fill="#734A36", width=4)
        draw.line((panel_x, row + 13, panel_x + 46, row + 13), fill=color, width=weight)
        draw.text((panel_x + 63, row), name.title(), font=body, fill=INK)
    draw.line((panel_x, 1334, panel_x + 46, 1334), fill=RIVER, width=3)
    draw.text((panel_x + 63, 1321), "Watercourse", font=body, fill=INK)

    draw.multiline_text((panel_x, 1420),
                        "Waterways and roads are widened for visibility.\n"
                        "Road length covers generated links between settlements.\n"
                        "Land-use shares estimate cover within the full region.",
                        font=minor, fill=MUTED, spacing=8)
    county_km = summary["county_road_grid"]["length_m"] / 1000
    draw.multiline_text((panel_x, 1530), f"County grid covers {county_km:,.0f} km before overlays.\n"
                        "Shown at street scale in the sandbox.",
                        font=minor, fill=MUTED, spacing=8)
    draw.line((110, 1658, panel_right, 1658), fill=RULE)
    draw.text((110, 1683), "Generated from the Survival Lab world atlas", font=minor, fill=MUTED)
    draw.text((panel_right, 1683), "One metre per world unit", font=minor, fill=MUTED,
              anchor="ra")
    image.save(target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed", type=int, default=731)
    parser.add_argument("--step-metres", type=int, default=500)
    parser.add_argument("--projected", action="store_true", help="Measure finished world tile surfaces")
    parser.add_argument("--output", type=Path, help="Directory for atlas.png and survey.json")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    survey = survey_atlas(root, args.seed, args.step_metres, args.projected)
    summary = summarize(survey)
    output = args.output or root / "local" / "evidence" / f"region-survey-{args.seed}"
    output.mkdir(parents=True, exist_ok=True)
    render(survey, summary, output / "atlas.png")
    (output / "survey.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(output.resolve())


if __name__ == "__main__":
    main()
