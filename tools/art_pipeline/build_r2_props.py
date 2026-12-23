"""Build R2 daily-life & venue props as PBR-textured, tangent-valid glTF 2.0 binaries.

Pure Python + crates/art_baker + assets/kits/shared_pbr (zero Blender CLI).
Generates:
  coffee_machine, moka_pot, breakfast_plate, radio_fixture, headphones_player,
  gaming_handheld, bicycle_parked, gym_equipment, karaoke_booth, restaurant_table.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import sys
import tempfile

ART_PIPELINE_DIR = Path(__file__).resolve().parent
TOOLS_DIR = ART_PIPELINE_DIR.parent
REPO_ROOT = ART_PIPELINE_DIR.parents[1]
for p in (str(ART_PIPELINE_DIR), str(TOOLS_DIR)):
    if p not in sys.path:
        sys.path.insert(0, p)

from build_court_props import Model, ROOT, cross, subtract, unit
from common.proc_guard import run_bounded
from ktx2_io import ensure_art_baker

R2_PROP_NAMES = (
    "coffee_machine",
    "moka_pot",
    "breakfast_plate",
    "radio_fixture",
    "headphones_player",
    "gaming_handheld",
    "bicycle_parked",
    "gym_equipment",
    "karaoke_booth",
    "restaurant_table",
)


def _cylinder(
    m: Model,
    mat: int,
    center: tuple[float, float, float],
    r_bottom: float,
    r_top: float,
    height: float,
    sides: int = 12,
    axis: str = "y",
) -> None:
    cx, cy, cz = center
    half = height * 0.5
    ring0: list[tuple[float, float, float]] = []
    ring1: list[tuple[float, float, float]] = []
    for i in range(sides):
        t = math.tau * i / sides
        c, s = math.cos(t), math.sin(t)
        if axis == "y":
            ring0.append((cx + r_bottom * c, cy - half, cz + r_bottom * s))
            ring1.append((cx + r_top * c, cy + half, cz + r_top * s))
        elif axis == "x":
            ring0.append((cx - half, cy + r_bottom * c, cz + r_bottom * s))
            ring1.append((cx + half, cy + r_top * c, cz + r_top * s))
        else:
            ring0.append((cx + r_bottom * c, cy + r_bottom * s, cz - half))
            ring1.append((cx + r_top * c, cy + r_top * s, cz + half))
    for i in range(sides):
        j = (i + 1) % sides
        m.quad(mat, [ring0[i], ring0[j], ring1[j], ring1[i]])
    # Cap ends with fan quads
    if r_bottom > 1e-4:
        bot_c = (cx, cy - half, cz) if axis == "y" else ((cx - half, cy, cz) if axis == "x" else (cx, cy, cz - half))
        for i in range(0, sides, 2):
            p1 = ring0[i]
            p2 = ring0[(i + 1) % sides]
            p3 = ring0[(i + 2) % sides]
            m.quad(mat, [bot_c, p3, p2, p1])
    if r_top > 1e-4:
        top_c = (cx, cy + half, cz) if axis == "y" else ((cx + half, cy, cz) if axis == "x" else (cx, cy, cz + half))
        for i in range(0, sides, 2):
            p1 = ring1[i]
            p2 = ring1[(i + 1) % sides]
            p3 = ring1[(i + 2) % sides]
            m.quad(mat, [top_c, p1, p2, p3])


def _rod(
    m: Model,
    mat: int,
    a: tuple[float, float, float],
    b: tuple[float, float, float],
    ra: float,
    rb: float,
    sides: int = 8,
) -> None:
    delta = subtract(b, a)
    if math.hypot(*delta) < 1e-5:
        return
    axis = unit(delta)
    ref = (0.0, 0.0, 1.0) if abs(axis[2]) < 0.85 else (1.0, 0.0, 0.0)
    u = unit(cross(axis, ref))
    v = unit(cross(axis, u))

    def pt(c: tuple[float, float, float], r: float, idx: int) -> tuple[float, float, float]:
        t = math.tau * idx / sides
        ct, st = math.cos(t), math.sin(t)
        return (
            c[0] + r * (u[0] * ct + v[0] * st),
            c[1] + r * (u[1] * ct + v[1] * st),
            c[2] + r * (u[2] * ct + v[2] * st),
        )

    for i in range(sides):
        m.quad(mat, [pt(a, ra, i), pt(a, ra, i + 1), pt(b, rb, i + 1), pt(b, rb, i)])


def _wheel(
    m: Model,
    tire_mat: int,
    rim_mat: int,
    center: tuple[float, float, float],
    radius: float,
    tire_r: float,
    segments: int = 16,
) -> None:
    cx, cy, cz = center
    for i in range(segments):
        t0 = math.tau * i / segments
        t1 = math.tau * (i + 1) / segments
        p0 = (cx, cy + radius * math.sin(t0), cz + radius * math.cos(t0))
        p1 = (cx, cy + radius * math.sin(t1), cz + radius * math.cos(t1))
        _rod(m, tire_mat, p0, p1, tire_r, tire_r, sides=6)
        if i % 2 == 0:
            _rod(m, rim_mat, center, p0, 0.005, 0.005, sides=4)


def build_coffee_machine(inputs: Path) -> Model:
    m = Model("coffee_machine", inputs)
    enamel = m.material("Espresso enamel housing", (0.16, 0.22, 0.23), 0.55, 0.15, pbr_trim="painted-metal")
    steel = m.material("Brushed stainless trim", (0.78, 0.80, 0.81), 0.30, 1.0, pbr_trim="brushed-aluminum")
    copper = m.material("Copper boiler accent", (0.72, 0.36, 0.20), 0.38, 1.0, pbr_trim="copper")
    glass = m.material("Porcelain carafe", (0.90, 0.92, 0.91), 0.20, 0.0, pbr_trim="porcelain")
    rubber = m.material("Matte rubber base", (0.08, 0.08, 0.09), 0.88, 0.0, pbr_trim="rubber")

    # Rubber feet & base tray
    m.beveled_box(rubber, (0.0, 0.014, 0.0), (0.24, 0.028, 0.26), bevel=0.004)
    m.beveled_box(steel, (0.0, 0.036, -0.055), (0.22, 0.018, 0.13), bevel=0.003)
    # Main rear tower & water tank
    m.beveled_box(enamel, (0.0, 0.175, 0.055), (0.23, 0.29, 0.14), bevel=0.008)
    # Overhanging brew head & top cup warmer
    m.beveled_box(enamel, (0.0, 0.285, -0.035), (0.23, 0.075, 0.18), bevel=0.007)
    m.beveled_box(steel, (0.0, 0.328, 0.015), (0.21, 0.012, 0.21), bevel=0.003)
    # Grouphead & portafilter handle
    _cylinder(m, steel, (0.0, 0.225, -0.065), 0.038, 0.038, 0.034, sides=12)
    _rod(m, rubber, (0.0, 0.220, -0.095), (0.0, 0.215, -0.175), 0.011, 0.014, sides=8)
    # Copper pressure gauge & switch trim
    _cylinder(m, copper, (0.0, 0.285, -0.126), 0.022, 0.022, 0.012, sides=12, axis="z")
    # Carafe / mug sitting on drip tray
    _cylinder(m, glass, (0.0, 0.105, -0.065), 0.046, 0.038, 0.115, sides=12)
    m.beveled_box(rubber, (0.0, 0.155, -0.065), (0.082, 0.014, 0.082), bevel=0.003)
    return m


def build_moka_pot(inputs: Path) -> Model:
    m = Model("moka_pot", inputs)
    alloy = m.material("Octagonal cast aluminum", (0.80, 0.82, 0.83), 0.32, 1.0, pbr_trim="brushed-aluminum")
    bakelite = m.material("Bakelite handle and knob", (0.09, 0.09, 0.10), 0.82, 0.0, pbr_trim="rubber")
    brass = m.material("Brass safety valve", (0.78, 0.62, 0.30), 0.36, 1.0, pbr_trim="brass")

    # Octagonal boiler base, narrow waist, flared upper pot, tapered lid
    _cylinder(m, alloy, (0.0, 0.042, 0.0), 0.056, 0.042, 0.084, sides=8)
    _cylinder(m, alloy, (0.0, 0.092, 0.0), 0.036, 0.038, 0.016, sides=8)
    _cylinder(m, alloy, (0.0, 0.142, 0.0), 0.038, 0.054, 0.086, sides=8)
    _cylinder(m, alloy, (0.0, 0.194, 0.0), 0.052, 0.016, 0.018, sides=8)
    # Lid knob & hinged handle
    _cylinder(m, bakelite, (0.0, 0.212, 0.0), 0.011, 0.014, 0.018, sides=8)
    m.beveled_box(bakelite, (0.0, 0.155, 0.068), (0.016, 0.072, 0.036), bevel=0.003)
    _cylinder(m, brass, (0.046, 0.058, 0.0), 0.006, 0.006, 0.010, sides=6, axis="x")
    return m


def build_breakfast_plate(inputs: Path) -> Model:
    m = Model("breakfast_plate", inputs)
    porcelain = m.material("Glazed dinner plate", (0.94, 0.93, 0.89), 0.22, 0.0, pbr_trim="porcelain")
    toast = m.material("Toasted bread", (0.72, 0.50, 0.25), 0.78, 0.0, pbr_trim="oak-timber")
    ham = m.material("Cured breakfast ham", (0.78, 0.42, 0.38), 0.62, 0.0, pbr_trim="leather")
    egg_yolk = m.material("Fried egg yolk", (0.92, 0.68, 0.15), 0.35, 0.0, pbr_trim="porcelain")
    steel = m.material("Cutlery steel", (0.76, 0.78, 0.79), 0.30, 1.0, pbr_trim="bare-steel")

    # Dinner plate + side coffee cup
    _cylinder(m, porcelain, (0.0, 0.012, 0.0), 0.095, 0.130, 0.024, sides=16)
    _cylinder(m, porcelain, (0.145, 0.038, -0.055), 0.030, 0.034, 0.076, sides=12)
    # Toast, ham, and fried egg on plate
    m.beveled_box(toast, (-0.045, 0.032, 0.030), (0.078, 0.014, 0.078), bevel=0.003)
    m.beveled_box(ham, (0.045, 0.030, 0.020), (0.070, 0.010, 0.055), bevel=0.002)
    _cylinder(m, porcelain, (-0.015, 0.028, -0.045), 0.040, 0.038, 0.008, sides=10)
    _cylinder(m, egg_yolk, (-0.015, 0.036, -0.045), 0.016, 0.012, 0.010, sides=8)
    # Fork & knife alongside plate
    m.beveled_box(steel, (-0.155, 0.006, 0.0), (0.014, 0.008, 0.165), bevel=0.002)
    m.beveled_box(steel, (0.155, 0.006, 0.035), (0.014, 0.008, 0.175), bevel=0.002)
    return m


def build_radio_fixture(inputs: Path) -> Model:
    m = Model("radio_fixture", inputs)
    walnut = m.material("Walnut radio cabinet", (0.36, 0.22, 0.13), 0.65, 0.0, pbr_trim="oak-timber")
    grille = m.material("Woven speaker cloth", (0.74, 0.69, 0.58), 0.88, 0.0, pbr_trim="linen-fabric")
    faceplate = m.material("Brushed dial plate", (0.78, 0.80, 0.77), 0.34, 1.0, pbr_trim="brushed-aluminum")
    brass = m.material("Brass tuning knobs", (0.80, 0.64, 0.32), 0.34, 1.0, pbr_trim="brass")
    steel = m.material("Whip antenna steel", (0.76, 0.78, 0.80), 0.30, 1.0, pbr_trim="bare-steel")

    m.beveled_box(walnut, (0.0, 0.095, 0.0), (0.31, 0.185, 0.13), bevel=0.008)
    m.beveled_box(grille, (-0.055, 0.098, -0.064), (0.155, 0.130, 0.008), bevel=0.002)
    m.beveled_box(faceplate, (0.082, 0.125, -0.064), (0.095, 0.048, 0.008), bevel=0.002)
    for dx in (0.055, 0.108):
        _cylinder(m, brass, (dx, 0.062, -0.072), 0.015, 0.014, 0.016, sides=10, axis="z")
    _rod(m, steel, (0.12, 0.188, 0.04), (0.14, 0.36, 0.05), 0.004, 0.002, sides=6)
    return m


def build_headphones_player(inputs: Path) -> Model:
    m = Model("headphones_player", inputs)
    player_body = m.material("Disc player shell", (0.22, 0.27, 0.31), 0.52, 0.15, pbr_trim="painted-metal")
    lid_trim = m.material("Brushed lid ring", (0.78, 0.80, 0.82), 0.32, 1.0, pbr_trim="brushed-aluminum")
    leather = m.material("Padded headphone leather", (0.14, 0.12, 0.11), 0.60, 0.0, pbr_trim="leather")
    rubber = m.material("Headphone cord", (0.08, 0.08, 0.08), 0.88, 0.0, pbr_trim="rubber")

    # Portable disc player
    _cylinder(m, player_body, (-0.045, 0.016, 0.0), 0.070, 0.068, 0.032, sides=14)
    _cylinder(m, lid_trim, (-0.045, 0.033, 0.0), 0.052, 0.052, 0.004, sides=14)
    # Over-ear headphones resting beside player
    for sz in (-0.048, 0.048):
        _cylinder(m, leather, (0.065, 0.036, sz), 0.036, 0.032, 0.028, sides=10, axis="z")
    for i in range(6):
        t0 = math.pi * i / 6.0
        t1 = math.pi * (i + 1) / 6.0
        _rod(
            m,
            leather,
            (0.065, 0.055 + 0.065 * math.sin(t0), 0.050 * math.cos(t0)),
            (0.065, 0.055 + 0.065 * math.sin(t1), 0.050 * math.cos(t1)),
            0.009,
            0.009,
            sides=6,
        )
    _rod(m, rubber, (0.025, 0.018, 0.0), (0.065, 0.020, -0.048), 0.003, 0.003, sides=6)
    return m


def build_gaming_handheld(inputs: Path) -> Model:
    m = Model("gaming_handheld", inputs)
    shell = m.material("Handheld console shell", (0.20, 0.30, 0.36), 0.48, 0.15, pbr_trim="painted-metal")
    screen = m.material("Backlit LCD lens", (0.28, 0.48, 0.44), 0.22, 0.0, pbr_trim="emissive-optic")
    buttons = m.material("Rubber control pad", (0.10, 0.10, 0.12), 0.85, 0.0, pbr_trim="rubber")
    brass = m.material("Dock contact pins", (0.82, 0.65, 0.30), 0.34, 1.0, pbr_trim="brass")

    m.beveled_box(shell, (0.0, 0.016, 0.0), (0.175, 0.028, 0.088), bevel=0.006)
    m.beveled_box(screen, (0.0, 0.031, 0.0), (0.094, 0.004, 0.062), bevel=0.001)
    # D-pad + action buttons
    m.beveled_box(buttons, (-0.064, 0.032, 0.0), (0.024, 0.006, 0.008), bevel=0.001)
    m.beveled_box(buttons, (-0.064, 0.032, 0.0), (0.008, 0.006, 0.024), bevel=0.001)
    _cylinder(m, buttons, (0.066, 0.032, -0.010), 0.007, 0.007, 0.006, sides=8)
    _cylinder(m, buttons, (0.058, 0.032, 0.012), 0.007, 0.007, 0.006, sides=8)
    m.beveled_box(brass, (0.0, 0.003, 0.036), (0.032, 0.004, 0.008), bevel=0.001)
    return m


def build_bicycle_parked(inputs: Path) -> Model:
    m = Model("bicycle_parked", inputs)
    frame = m.material("Painted steel bicycle frame", (0.18, 0.38, 0.34), 0.50, 0.20, pbr_trim="painted-metal")
    steel = m.material("Chrome spokes and chainring", (0.76, 0.78, 0.80), 0.32, 1.0, pbr_trim="bare-steel")
    rubber = m.material("Bicycle tires", (0.10, 0.10, 0.11), 0.88, 0.0, pbr_trim="rubber")
    leather = m.material("Leather saddle and grips", (0.36, 0.21, 0.12), 0.58, 0.0, pbr_trim="leather")
    brass = m.material("Brass handlebar bell", (0.80, 0.64, 0.30), 0.34, 1.0, pbr_trim="brass")

    # Front (-Z) and Rear (+Z) wheels
    front_hub = (0.0, 0.34, -0.54)
    rear_hub = (0.0, 0.34, 0.52)
    bb = (0.0, 0.31, 0.08)
    seat_cluster = (0.0, 0.74, 0.20)
    head_top = (0.0, 0.77, -0.34)
    head_bot = (0.0, 0.63, -0.39)

    _wheel(m, rubber, steel, front_hub, 0.315, 0.024, segments=16)
    _wheel(m, rubber, steel, rear_hub, 0.315, 0.024, segments=16)
    # Diamond frame + fork + chainstays
    for a, b in (
        (bb, seat_cluster),
        (seat_cluster, head_top),
        (bb, head_bot),
        (head_bot, head_top),
        (rear_hub, seat_cluster),
        (rear_hub, bb),
        (front_hub, head_bot),
    ):
        _rod(m, frame, a, b, 0.017, 0.017, sides=6)
    # Seatpost & saddle
    _rod(m, steel, seat_cluster, (0.0, 0.86, 0.23), 0.013, 0.013, sides=6)
    m.beveled_box(leather, (0.0, 0.88, 0.24), (0.13, 0.045, 0.24), bevel=0.010)
    # Stem, handlebars, grips & bell
    _rod(m, steel, head_top, (0.0, 0.92, -0.32), 0.013, 0.013, sides=6)
    _rod(m, steel, (-0.25, 0.93, -0.31), (0.25, 0.93, -0.31), 0.012, 0.012, sides=6)
    for sx in (-1.0, 1.0):
        _rod(m, leather, (sx * 0.18, 0.93, -0.31), (sx * 0.27, 0.93, -0.30), 0.016, 0.016, sides=6)
    _cylinder(m, brass, (0.11, 0.955, -0.31), 0.020, 0.012, 0.018, sides=8)
    # Kickstand & pedal crank
    _rod(m, steel, (-0.03, 0.28, 0.14), (-0.14, 0.01, 0.16), 0.009, 0.008, sides=5)
    _cylinder(m, steel, bb, 0.075, 0.075, 0.014, sides=10, axis="x")
    return m


def build_gym_equipment(inputs: Path) -> Model:
    m = Model("gym_equipment", inputs)
    frame = m.material("Powdercoated gym rack", (0.20, 0.22, 0.24), 0.56, 0.18, pbr_trim="painted-metal")
    steel = m.material("Knurled steel barbell", (0.76, 0.78, 0.80), 0.34, 1.0, pbr_trim="bare-steel")
    leather = m.material("Bench vinyl leather", (0.16, 0.19, 0.21), 0.58, 0.0, pbr_trim="leather")
    rubber = m.material("Rubber bumper plates", (0.09, 0.09, 0.10), 0.90, 0.0, pbr_trim="rubber")

    # Rack base & twin uprights
    for sx in (-0.42, 0.42):
        m.beveled_box(rubber, (sx, 0.02, 0.0), (0.09, 0.04, 1.05), bevel=0.004)
        m.beveled_box(frame, (sx, 0.98, 0.28), (0.06, 1.90, 0.06), bevel=0.005)
        m.beveled_box(frame, (sx, 0.06, 0.0), (0.06, 0.06, 0.98), bevel=0.004)
    m.beveled_box(frame, (0.0, 1.90, 0.28), (0.90, 0.06, 0.06), bevel=0.005)
    # Bench & leather pad
    m.beveled_box(frame, (0.0, 0.22, -0.18), (0.16, 0.36, 0.06), bevel=0.004)
    m.beveled_box(frame, (0.0, 0.22, -0.45), (0.28, 0.05, 0.65), bevel=0.004)
    m.beveled_box(leather, (0.0, 0.44, -0.14), (0.30, 0.08, 0.96), bevel=0.012)
    # Racked barbell + bumper plates
    _rod(m, steel, (-0.82, 1.18, 0.22), (0.82, 1.18, 0.22), 0.018, 0.018, sides=8)
    for sx in (-1.0, 1.0):
        for offset in (0.60, 0.66):
            _cylinder(m, rubber, (sx * offset, 1.18, 0.22), 0.19, 0.19, 0.042, sides=14, axis="x")
    return m


def build_karaoke_booth(inputs: Path) -> Model:
    m = Model("karaoke_booth", inputs)
    wood = m.material("Acoustic oak paneling", (0.56, 0.40, 0.24), 0.68, 0.0, pbr_trim="oak-timber")
    fabric = m.material("Acoustic wall baffle", (0.45, 0.24, 0.26), 0.90, 0.0, pbr_trim="linen-fabric")
    console = m.material("Karaoke cabinet metal", (0.16, 0.18, 0.22), 0.52, 0.20, pbr_trim="painted-metal")
    screen = m.material("Display glass", (0.24, 0.42, 0.52), 0.20, 0.0, pbr_trim="clear-glass")
    mic = m.material("Brushed mic stand", (0.78, 0.80, 0.82), 0.30, 1.0, pbr_trim="brushed-aluminum")
    bench = m.material("Lounge bench leather", (0.24, 0.16, 0.14), 0.58, 0.0, pbr_trim="leather")

    # Acoustic booth backing & side wings
    m.beveled_box(wood, (0.0, 0.82, 0.36), (1.16, 1.64, 0.06), bevel=0.008)
    m.beveled_box(fabric, (0.0, 0.95, 0.32), (0.98, 1.18, 0.03), bevel=0.005)
    for sx in (-0.56, 0.56):
        m.beveled_box(wood, (sx, 0.82, 0.0), (0.06, 1.64, 0.72), bevel=0.008)
    # Console pedestal & display monitor
    m.beveled_box(console, (0.0, 0.48, -0.22), (0.52, 0.96, 0.32), bevel=0.008)
    m.beveled_box(screen, (0.0, 1.18, -0.20), (0.64, 0.42, 0.05), bevel=0.006)
    # Mic stand & microphone
    _cylinder(m, console, (-0.34, 0.02, -0.18), 0.13, 0.12, 0.036, sides=10)
    _rod(m, mic, (-0.34, 0.04, -0.18), (-0.34, 1.24, -0.18), 0.012, 0.010, sides=8)
    _cylinder(m, mic, (-0.34, 1.28, -0.20), 0.024, 0.018, 0.085, sides=8, axis="z")
    # Bench seat
    m.beveled_box(bench, (0.0, 0.44, 0.18), (0.98, 0.12, 0.36), bevel=0.010)
    m.beveled_box(console, (0.0, 0.20, 0.18), (0.92, 0.38, 0.30), bevel=0.006)
    return m


def build_restaurant_table(inputs: Path) -> Model:
    m = Model("restaurant_table", inputs)
    oak = m.material("Bistro oak tabletop", (0.58, 0.40, 0.22), 0.64, 0.0, pbr_trim="oak-timber")
    iron = m.material("Cast iron pedestal", (0.14, 0.15, 0.16), 0.68, 0.85, pbr_trim="bare-steel")
    linen = m.material("Folded table linen", (0.92, 0.90, 0.84), 0.90, 0.0, pbr_trim="linen-fabric")
    porcelain = m.material("Tableware porcelain", (0.95, 0.94, 0.90), 0.22, 0.0, pbr_trim="porcelain")
    brass = m.material("Brass table lamp", (0.80, 0.64, 0.30), 0.34, 1.0, pbr_trim="brass")

    # Cast iron cross base & column
    m.beveled_box(iron, (0.0, 0.022, 0.0), (0.56, 0.044, 0.10), bevel=0.005)
    m.beveled_box(iron, (0.0, 0.022, 0.0), (0.10, 0.044, 0.56), bevel=0.005)
    _cylinder(m, iron, (0.0, 0.38, 0.0), 0.045, 0.040, 0.68, sides=10)
    # Oak tabletop
    m.beveled_box(oak, (0.0, 0.74, 0.0), (1.06, 0.045, 0.86), bevel=0.008)
    # Place settings on opposite sides + center brass lamp
    for sz in (-0.25, 0.25):
        _cylinder(m, porcelain, (0.0, 0.772, sz), 0.105, 0.125, 0.018, sides=14)
        m.beveled_box(linen, (-0.18, 0.772, sz), (0.09, 0.016, 0.16), bevel=0.003)
    _cylinder(m, brass, (0.0, 0.82, 0.0), 0.042, 0.028, 0.11, sides=10)
    _cylinder(m, porcelain, (0.0, 0.91, 0.0), 0.075, 0.052, 0.08, sides=10)
    return m


BUILDERS = {
    "coffee_machine": build_coffee_machine,
    "moka_pot": build_moka_pot,
    "breakfast_plate": build_breakfast_plate,
    "radio_fixture": build_radio_fixture,
    "headphones_player": build_headphones_player,
    "gaming_handheld": build_gaming_handheld,
    "bicycle_parked": build_bicycle_parked,
    "gym_equipment": build_gym_equipment,
    "karaoke_booth": build_karaoke_booth,
    "restaurant_table": build_restaurant_table,
}


def build_all(output_dir: Path, inputs_dir: Path) -> list[Path]:
    output_dir.mkdir(parents=True, exist_ok=True)
    written: list[Path] = []
    for name in R2_PROP_NAMES:
        model = BUILDERS[name](inputs_dir)
        model.write(output_dir)
        written.append(output_dir / f"{name}.glb")

    # Weld vertices, compute MikkTSpace tangents, and bake LODs via art_baker
    baker = ensure_art_baker()
    manifest_payload = {
        "config": {
            "embedded_uri_map": {},
            "shared_pbr": {},
            "name_rules": [],
            "catalog_strict_glbs": {},
        },
        "glbs": [str(p) for p in written],
    }
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        manifest_path = tmp_dir / "r2_props_manifest.json"
        report_path = tmp_dir / "r2_props_report.json"
        manifest_path.write_text(json.dumps(manifest_payload), encoding="utf-8")
        run_bounded(
            [
                str(baker),
                "optimize-glb-batch",
                "--manifest",
                str(manifest_path),
                "--report-out",
                str(report_path),
            ],
            timeout_s=120.0,
            check=True,
        )
    print(f"[r2_props] built & MikkTSpace-optimized {len(written)} R2 GLBs in {output_dir}")
    return written


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs", type=Path, default=ART_PIPELINE_DIR / "inputs")
    parser.add_argument("--output", type=Path, default=ROOT / "assets/kits/models")
    args = parser.parse_args()
    build_all(args.output.resolve(), args.inputs.resolve())
    return 0


if __name__ == "__main__":
    sys.exit(main())
