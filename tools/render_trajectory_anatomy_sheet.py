#!/usr/bin/env python3
"""Render Slide 116 — v29d Resident Life-Trajectory Observatory & 8-Gate Rationality Anatomy Sheet.

Reads the live 2,000-resident x 365-day JSON emitted by
`sandbox_world::trajectory_observatory` and renders a high-contrast analytical dashboard:
  - Top Banner: 8/8 Rationality Gates (`R1`–`R8`), 0/4,380 Axiomatic Ontology violations (`A01`–`A08`),
    trait-behavior Pearson correlations (`r_care`, `r_camp`, `r_res`), Shannon entropy & BoM fill rate.
  - Left Panels: 365-day longitudinal trajectories (Conatus, Burnout, Savings, Skill Mastery) for
    4 representative stratified spotlight residents with Day 120–160 Maritime Port Shock shaded!
  - Right Top: 12-Resident x 365-Day Color-Coded Assemblage Behavior Heatmap (shows real diversity,
    zero zombie looping, and shock adaptation at a glance!).
  - Right Bottom: Macro Assemblage Distribution + Emergent Biopic Archetype Stratification & Gate Table.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ASSEMBLAGE_COLORS = [
    (224, 152, 62),  # 0 MatterShapingCraft (warm amber)
    (74, 178, 166),  # 1 CareOfTheSelfRest (spa teal)
    (186, 134, 212), # 2 PrestigeTrophyChase (royal violet)
    (96, 154, 232),  # 3 AmorFatiSelfOvercoming (glacier blue)
    (214, 78, 76),   # 4 RessentimentIntrigue (crimson)
    (234, 114, 174), # 5 SensoryCampImmersion (neon rose)
    (118, 196, 108), # 6 MutualRecognitionFeast (hearth green)
]
ASSEMBLAGE_SHORT = [
    "Craft", "CareOfSelf", "Prestige", "AmorFati", "Ressentiment", "Camp", "Feast"
]


def load_font(bold: bool, size: int):
    p = r"C:\Windows\Fonts\segoeuib.ttf" if bold else r"C:\Windows\Fonts\segoeui.ttf"
    try:
        return ImageFont.truetype(p, size)
    except Exception:
        return ImageFont.load_default()


def draw_series(draw: ImageDraw.ImageDraw, x0: int, y0: int, w: int, h: int, vals: list[float], vmin: float, vmax: float, col: tuple[int, int, int], width: int = 2) -> None:
    if len(vals) < 2:
        return
    span = max(1e-5, vmax - vmin)
    pts = []
    n = len(vals) - 1
    for i, v in enumerate(vals):
        px = x0 + int(i * w / n)
        py = y0 + h - int(((v - vmin) / span) * h)
        py = max(y0, min(y0 + h, py))
        pts.append((px, py))
    draw.line(pts, fill=col, width=width)


def main() -> None:
    if len(sys.argv) < 3:
        print("Usage: render_trajectory_anatomy_sheet.py <observatory.json> <out_slide.jpg>")
        sys.exit(2)
    in_json = Path(sys.argv[1])
    out_jpg = Path(sys.argv[2])
    data = json.loads(in_json.read_text(encoding="utf-8"))

    W, H = 2160, 1280
    im = Image.new("RGB", (W, H), (16, 19, 25))
    d = ImageDraw.Draw(im)

    fh = load_font(True, 26)
    fs = load_font(True, 17)
    fr = load_font(False, 15)
    ft = load_font(False, 13)

    # Top header banner
    d.rectangle([0, 0, W, 86], fill=(24, 30, 40))
    status_str = "ALL 8/8 RATIONALITY GATES PASS" if data["all_rationality_gates_passed"] else "GATE CHECK FAILED"
    d.text((22, 14), f"Slide 116 — v29d Resident Life-Trajectory Observatory & Axiomatic Rationality Anatomy ({data['resident_count']:,} Residents x {data['days_simulated']} Days = {data['resident_count'] * data['days_simulated']:,} Resident-Days)", fill=(242, 246, 252), font=fh)
    d.text((22, 50), f"{status_str} | Axiomatic Ontology (A01-A08): {data['total_spotlight_ontology_violations']}/{data['total_spotlight_ontology_checks']:,} violations | Entropy H={data['macro_cohort_report']['shannon_entropy_bits']:.2f}b | r(Care)={data['pearson_care_vs_burnout_affinity']:+.2f} r(Camp)={data['pearson_camp_vs_openness']:+.2f} r(Res)={data['pearson_ressentiment_vs_trait']:+.2f}", fill=(126, 232, 168), font=fs)

    # Left column: 4 diverse spotlight resident longitudinal curves (2x2 grid)
    spotlights = data["spotlights"]
    # Pick 4 most distinct spotlight archetypes/quintiles
    picked = [spotlights[0], spotlights[3], spotlights[6], spotlights[10]] if len(spotlights) >= 11 else spotlights[:4]
    gx0, gy0 = 22, 104
    pw, ph = 520, 275
    for idx, sp in enumerate(picked):
        r, c = divmod(idx, 2)
        px0 = gx0 + c * (pw + 18)
        py0 = gy0 + r * (ph + 18)
        d.rectangle([px0, py0, px0 + pw, py0 + ph], fill=(24, 28, 36), outline=(54, 62, 78))
        d.text((px0 + 12, py0 + 8), f"{sp['label']} (Q{sp['income_quintile']} | OntoErr={sp['ontology_violations']})", fill=(238, 242, 248), font=fs)
        d.text((px0 + 12, py0 + 30), f"Conatus={sp['final_conatus_01']:.2f}  Burnout={sp['mean_burnout_01']:.2f}  Skill={sp['final_skill_mastery']:.1f}  Savings=${sp['final_savings_usd']:.0f}", fill=(176, 188, 206), font=ft)

        # Plot box
        bx0, by0, bw, bh = px0 + 16, py0 + 54, pw - 32, ph - 82
        d.rectangle([bx0, by0, bx0 + bw, by0 + bh], fill=(18, 21, 28), outline=(44, 52, 66))
        # Shade Maritime Port Shock window Day 120..160
        sx0 = bx0 + int(120 * bw / 365)
        sx1 = bx0 + int(160 * bw / 365)
        d.rectangle([sx0, by0 + 1, sx1, by0 + bh - 1], fill=(56, 30, 32))
        d.text((sx0 + 3, by0 + 3), "Port Shock", fill=(235, 130, 120), font=ft)

        days = sp["days"]
        draw_series(d, bx0, by0, bw, bh, [x["conatus_01"] for x in days], 0.0, 1.0, (112, 214, 136), 2)
        draw_series(d, bx0, by0, bw, bh, [x["burnout_01"] for x in days], 0.0, 1.0, (232, 96, 86), 2)
        draw_series(d, bx0, by0, bw, bh, [x["skill_mastery"] / 100.0 for x in days], 0.0, 1.0, (98, 168, 242), 2)
        draw_series(d, bx0, by0, bw, bh, [min(1.0, x["sleep_debt_h"] / 10.0) for x in days], 0.0, 1.0, (236, 186, 84), 1)
        d.text((bx0, by0 + bh + 5), "Green: Conatus | Red: Burnout | Blue: Skill/100 | Gold: SleepDebt/10h  (Day 1..365)", fill=(160, 170, 186), font=ft)

    # Bottom-Left: 8-Gate Rationality & Ontology Verification Scorecard Table
    tx0, ty0, tw, th = 22, gy0 + 2 * (ph + 18), 2 * pw + 18, H - (gy0 + 2 * (ph + 18)) - 20
    d.rectangle([tx0, ty0, tx0 + tw, ty0 + th], fill=(24, 28, 36), outline=(54, 62, 78))
    d.text((tx0 + 14, ty0 + 10), "Automated 8-Gate Life-Sim Rationality & Axiomatic Ontology Scorecard (R1-R8)", fill=(240, 244, 250), font=fs)
    row_y = ty0 + 42
    for g in data["rationality_gates"]:
        badge_col = (46, 152, 88) if g["passed"] else (196, 56, 56)
        badge_txt = "PASS" if g["passed"] else "FAIL"
        d.rectangle([tx0 + 14, row_y, tx0 + 74, row_y + 24], fill=badge_col)
        d.text((tx0 + 24, row_y + 3), badge_txt, fill=(255, 255, 255), font=ft)
        d.text((tx0 + 86, row_y + 2), f"{g['gate_id']} {g['name']}", fill=(230, 236, 244), font=fr)
        d.text((tx0 + 615, row_y + 2), g["measured"], fill=(162, 224, 198), font=fr)
        row_y += 33

    # Right Top: 12-Resident x 365-Day Behavioral Assemblage Ribbon Heatmap
    rx0, ry0, rw, rh = tx0 + tw + 22, 104, W - (tx0 + tw + 44), 600
    d.rectangle([rx0, ry0, rx0 + rw, ry0 + rh], fill=(24, 28, 36), outline=(54, 62, 78))
    d.text((rx0 + 14, ry0 + 10), "12 Stratified Spotlight Residents x 365 Days — Daily Chosen Life Assemblage DNA", fill=(240, 244, 250), font=fs)
    # Legend strip
    lx = rx0 + 14
    for idx, name in enumerate(ASSEMBLAGE_SHORT):
        d.rectangle([lx, ry0 + 38, lx + 16, ry0 + 52], fill=ASSEMBLAGE_COLORS[idx])
        d.text((lx + 22, ry0 + 36), name, fill=(214, 222, 232), font=ft)
        lx += 136

    hm_x0 = rx0 + 240
    hm_w = rw - 258
    row_h = 38
    for i, sp in enumerate(spotlights[:12]):
        ry = ry0 + 68 + i * (row_h + 4)
        short_lbl = f"R{sp['resident_id']:04d} Q{sp['income_quintile']} {sp['emergent_archetype'][:16]}"
        d.text((rx0 + 14, ry + 10), short_lbl, fill=(210, 218, 228), font=ft)
        days = sp["days"]
        for day_i, rec in enumerate(days):
            cx0 = hm_x0 + int(day_i * hm_w / 365)
            cx1 = hm_x0 + int((day_i + 1) * hm_w / 365)
            col = ASSEMBLAGE_COLORS[rec["assemblage_idx"] % len(ASSEMBLAGE_COLORS)]
            d.rectangle([cx0, ry + 2, max(cx0 + 1, cx1), ry + row_h - 4], fill=col)
    # Shock bracket vertical markers
    for dmark, lbl, dx_off in [(120, "D120 Shock", -82), (160, "D160 End", 6)]:
        mx = hm_x0 + int(dmark * hm_w / 365)
        d.line([(mx, ry0 + 64), (mx, ry0 + 68 + 12 * (row_h + 4))], fill=(255, 255, 255), width=2)
        d.text((mx + dx_off, ry0 + rh - 24), lbl, fill=(246, 206, 140), font=ft)

    # Right Bottom: Macro 2,000-Resident Distribution & Emergent Biopic Archetype Breakdown
    bx0, by0, bw, bh = rx0, ry0 + rh + 18, rw, H - (ry0 + rh + 38)
    d.rectangle([bx0, by0, bx0 + bw, by0 + bh], fill=(24, 28, 36), outline=(54, 62, 78))
    d.text((bx0 + 14, by0 + 10), "Macro 2,000-Resident Coupled Economy & Emergent Biopic Stratification (730,000 Resident-Days)", fill=(240, 244, 250), font=fs)

    mcr = data["macro_cohort_report"]
    pcts = mcr["assemblage_pcts"]
    bar_y = by0 + 50
    for idx, pct in enumerate(pcts):
        d.text((bx0 + 16, bar_y + 2), f"{ASSEMBLAGE_SHORT[idx]:12s}", fill=(220, 226, 236), font=fr)
        bar_len = int((bw - 460) * min(1.0, pct / 40.0))
        d.rectangle([bx0 + 148, bar_y + 3, bx0 + 148 + max(4, bar_len), bar_y + 22], fill=ASSEMBLAGE_COLORS[idx])
        d.text((bx0 + 158 + max(4, bar_len), bar_y + 2), f"{pct:5.1f}%", fill=(236, 242, 248), font=fr)
        bar_y += 34

    # Right summary card inside bottom panel
    sx = bx0 + bw - 290
    sy = by0 + 48
    d.rectangle([sx, sy, bx0 + bw - 16, by0 + bh - 18], fill=(19, 23, 30), outline=(58, 68, 86))
    eb = mcr["emergent_biopic"]
    sup = mcr["supply_report"]
    lines = [
        ("Emergent Biopic Arcs:", (244, 212, 134)),
        (f"Amor Fati Sages: {eb['amor_fati_craft_sages']}", (126, 232, 168)),
        (f"Foucault Care Bal.: {eb['foucault_care_balancers']}", (108, 206, 202)),
        (f"Sontag Flaneurs: {eb['sontag_camp_flaneurs']}", (236, 134, 188)),
        (f"Ressentiment Rivals: {eb['ressentiment_rivals']}", (234, 108, 102)),
        ("", (0, 0, 0)),
        ("Coupled Supply Closure:", (244, 212, 134)),
        (f"Mean Fill Rate: {sup['mean_fill_rate_01'] * 100.0:.1f}%", (190, 226, 246)),
        (f"Real BoM Units: {sup['bom_real_units_consumed']:,.0f}", (190, 226, 246)),
        (f"POD Footprint: {mcr['pod_bytes_per_agent']} B/agent", (190, 226, 246)),
        (f"20M-Scale RAM: {mcr['pod_bytes_per_agent'] * 20_000_000 / 1e9:.2f} GB", (126, 232, 168)),
    ]
    ly = sy + 12
    for txt, col in lines:
        if txt:
            d.text((sx + 12, ly), txt, fill=col, font=fr)
        ly += 24

    out_jpg.parent.mkdir(parents=True, exist_ok=True)
    im.save(out_jpg, quality=93)
    print(f"[SAVED SLIDE 116] {out_jpg}")


if __name__ == "__main__":
    main()
