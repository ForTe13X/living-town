"""Report 12 Phase P3 — 6-gate offline shadow validator for candidate commonsense rule packs.

Checks a baseline or patched `commonsense_v1.json` (optionally applying `proposed_patch.json` from
`tools/slm_trace_critic.py` strictly inside a temporary copy — never overwriting the live pack):
  Gate 1: Schema version, duplicate IDs, trait/action vocabulary & soft weight bounds [-8000, 8000].
  Gate 2: Repair directive syntax & completeness on every hard axiom (>= 1 known repair verb).
  Gate 3: Deterministic SHA-256 content-hash stamp & structural diff against baseline pack.
  Gate 4: Rust counterfactual unit tests (`cargo test -p sandbox_world --lib --locked -- commonsense::`).
  Gate 5: Recorded JSONL trace replay check (verifies candidate introduces zero regression in axioms).
  Gate 6: Frozen `v215` worldgen determinism fixture check (`atlas-42-v215.bin` prefix unchanged).
"""
import argparse
import copy
import hashlib
import json
import os
import pathlib
import subprocess
import sys

OBJECT_TRAITS = {
    "MOISTURE_SENSITIVE", "WEATHERPROOF_AUDIO", "PLATED_MEAL", "HANDHELD_EDIBLE",
    "HOT_BEVERAGE", "COLD_BEVERAGE", "REQUIRES_TWO_HANDS", "CONCEALABLE_POCKET",
    "CARRY_BAG", "RETAIL_UNPAID", "HEAT_HAZARD", "NOISE_EMITTING",
    "RAIN_SHIELD", "WORK_TOOL", "PERSONAL_HYGIENE", "LIGHT_SOURCE",
}
SPACE_TRAITS = {
    "OVERHEAD_SHELTER", "ENCLOSED_INDOOR", "SEAT_SUPPORT", "TABLE_SUPPORT",
    "SUPINE_SUPPORT", "PRIVATE_ENCLOSURE", "EXCLUSIVE_SLOT", "GARMENT_STORAGE",
    "PLUMBING_HYGIENE", "PLUMBING_BASIN", "PLUMBING_TOILET", "COOKING_HEAT",
    "COLD_STORAGE", "HOME_DWELLING", "WORKPLACE_ZONE", "PUBLIC_ZONE",
    "RESTRICTED_STAFF", "QUIET_NORM", "VEHICLE_CABIN", "POWERED",
    "WATER_ACTIVE", "FORMAL_VENUE", "ATHLETIC_VENUE", "SANITARY_HAZARD",
    # v8d (Report 16) urban planning & community bits 24..=29
    "THIRD_PLACE", "CIVIC_COMMONS", "TRANSIT_WAIT", "SCHOOL_ZONE",
    "CO_DINING", "QUIET_RESIDENTIAL",
    # v9a (Report 17) modular venue bits 30..=39
    "LIVE_MUSIC", "STAGE_VIEW", "DANCE_FLOOR", "DRIVE_THRU",
    "MOBILE_VENDOR", "OUTDOOR_PATIO", "POOL_SPA", "VALET_ARRIVAL",
    "LATE_NIGHT", "DRESS_SMART",
}
GARMENT_TRAITS = {
    "SLEEPWEAR", "OUTDOOR_ACCEPTABLE", "INSULATED", "WATER_RESISTANT",
    "WORK_APPROPRIATE", "ATHLETIC_FLEX", "FORMAL_GRADE", "INDOOR_SOCKS_ONLY",
    "DISROBED_WASHING",
}
ACTION_CLASSES = {
    "Other", "ConsumeMeal", "CookMeal", "ChangeClothing", "Hygiene",
    "Rest", "Commute", "Work", "Leisure", "EmergencyAid",
}
BOOL_LEAVES = {
    "weather_precipitating", "space_occupied_by_other", "action_is_stationary",
    "actor_seated", "actor_lying", "actor_moving", "actor_riding",
    "actor_on_shift", "actor_has_media", "actor_carrying_visible_bag",
    "actor_wet", "night_sleep_window",
    # v8d (Report 16) demographic/social/temporal leaves
    "actor_is_youth", "actor_is_retiree", "has_household_bond",
    "has_friend_present", "venue_open_now", "school_in_session",
}
REPAIR_VERBS = {
    "seek_nearby_space", "seek_nearby_space_without", "substitute_media",
    "stow_media", "degrade_action", "degrade_item", "wait_outside_door",
    "deposit_carry_bag_at_home", "clear_stationary_action_until_arrival",
    "set_action", "exit_restricted_zone", "relocate_to_matching_venue",
    "log_gap_and_skip",
}
AXIOM_TIERS = {"Physical", "Custody", "Spatial", "SocialStrict"}
EXPECTED_ATLAS_PREFIX = "3717faedb8f96c1d"


def validate_expr(expr, errs: list[str], ctx: str) -> None:
    if isinstance(expr, str):
        if expr not in BOOL_LEAVES:
            errs.append(f"{ctx}: unknown boolean leaf '{expr}'")
        return
    if not isinstance(expr, dict) or len(expr) != 1:
        errs.append(f"{ctx}: expected single-key dict or bool string, got {expr!r}")
        return
    key, val = next(iter(expr.items()))
    if key in ("all", "any") and isinstance(val, list):
        for i, item in enumerate(val):
            validate_expr(item, errs, f"{ctx}.{key}[{i}]")
    elif key == "not":
        validate_expr(val, errs, f"{ctx}.not")
    elif key == "object_or_media_has":
        if val not in OBJECT_TRAITS:
            errs.append(f"{ctx}: unknown ObjectTraits '{val}'")
    elif key == "space_has":
        if val not in SPACE_TRAITS:
            errs.append(f"{ctx}: unknown SpaceTraits '{val}'")
    elif key == "garment_has":
        if val not in GARMENT_TRAITS:
            errs.append(f"{ctx}: unknown GarmentTraits '{val}'")
    elif key == "action_class":
        if val not in ACTION_CLASSES:
            errs.append(f"{ctx}: unknown ActionClass '{val}'")
    elif key == "action_is":
        if not isinstance(val, str) or not val:
            errs.append(f"{ctx}: action_is must be non-empty string")
    elif key == "temp_below_c":
        if not isinstance(val, int) or not (-80 <= val <= 80):
            errs.append(f"{ctx}: temp_below_c out of range [-80, 80]: {val!r}")
    else:
        errs.append(f"{ctx}: unknown operator '{key}'")


def eval_expr_on_tuple(expr, row: dict) -> bool:
    if isinstance(expr, str):
        posture = row.get("posture", "")
        weather = row.get("weather", "")
        hour = int(row.get("hour", 12))
        obj = set(row.get("object_traits") or [])
        mapping = {
            "weather_precipitating": weather in ("light_rain", "rain", "heavy_storm", "snow"),
            "space_occupied_by_other": bool(row.get("occupied_by_other", False)),
            "action_is_stationary": row.get("action") in {
                "UseToilet", "TakeShower", "MakeCoffeeElectric", "MakeCoffeeMokaPot",
                "PrepareBreakfast", "PrepareBreakfastVariant", "EatMeal", "ChangeClothes",
                "WorkShift", "LunchBreak", "BrushTeeth", "SetAlarm", "Sleep",
            },
            "actor_seated": posture in ("seated", "lying", "riding"),
            "actor_lying": posture == "lying",
            "actor_moving": posture == "moving",
            "actor_riding": posture == "riding",
            "actor_on_shift": bool(row.get("on_shift", False)),
            "actor_has_media": row.get("media", "none") != "none",
            "actor_carrying_visible_bag": "CARRY_BAG" in obj and (
                row.get("room", "").startswith("exterior") or "retail" in row.get("room", "")
            ),
            "actor_wet": "WET" in (row.get("conditions") or []),
            "night_sleep_window": hour < 6 or hour >= 23,
            "actor_is_youth": bool(row.get("actor_is_youth", False)),
            "actor_is_retiree": bool(row.get("actor_is_retiree", False)),
            "has_household_bond": bool(row.get("has_household_bond", False)),
            "has_friend_present": bool(row.get("has_friend_present", False)),
            "venue_open_now": bool(row.get("venue_open_now", False)),
            "school_in_session": bool(row.get("school_in_session", False)),
        }
        return mapping.get(expr, False)
    key, val = next(iter(expr.items()))
    if key == "all":
        return all(eval_expr_on_tuple(x, row) for x in val)
    if key == "any":
        return any(eval_expr_on_tuple(x, row) for x in val)
    if key == "not":
        return not eval_expr_on_tuple(val, row)
    if key == "object_or_media_has":
        return val in (row.get("object_traits") or [])
    if key == "space_has":
        return val in (row.get("space_traits") or [])
    if key == "garment_has":
        return val in (row.get("garment_traits") or [])
    if key == "action_is":
        return row.get("action") == val
    if key == "temp_below_c":
        tb = row.get("temp_bucket", "mild")
        approx = {"freezing": -4, "cold": 3, "cool": 10, "mild": 18, "warm": 28}.get(tb, 15)
        return approx < val
    if key == "action_class":
        act = row.get("action", "")
        cls_map = {
            "EatMeal": "ConsumeMeal", "LunchBreak": "ConsumeMeal",
            "PrepareBreakfast": "CookMeal", "MakeCoffeeElectric": "CookMeal",
            "ChangeClothes": "ChangeClothing", "UseToilet": "Hygiene",
            "TakeShower": "Hygiene", "BrushTeeth": "Hygiene",
            "WakeUp": "Rest", "Sleep": "Rest", "SetAlarm": "Rest",
            "CommuteTravel": "Commute", "WorkShift": "Work",
            "LeisureActivity": "Leisure",
        }
        return cls_map.get(act, "Other") == val
    return False


def apply_patch(baseline: dict, patch: dict) -> tuple[dict, list[str]]:
    cand = copy.deepcopy(baseline)
    applied: list[str] = []
    for prop in patch.get("proposals", []):
        kind = prop.get("kind")
        spec = prop.get("spec")
        if kind == "soft_clause" and isinstance(spec, dict):
            if all(c["id"] != spec.get("id") for c in cand.get("soft_clauses", [])):
                cand.setdefault("soft_clauses", []).append(spec)
                applied.append(f"+soft:{spec.get('id')}")
        elif kind == "hard_axiom" and isinstance(spec, dict):
            if all(a["id"] != spec.get("id") for a in cand.get("hard_axioms", [])):
                cand.setdefault("hard_axioms", []).append(spec)
                applied.append(f"+hard:{spec.get('id')}")
    return cand, applied


def apply_overlay(baseline: dict, overlay: dict) -> tuple[dict, list[str]]:
    """Merge an optional rule overlay JSON (e.g. `assets/rules/overlays/*.json`) in memory."""
    if overlay.get("schema_version") != 1:
        raise ValueError(f"unsupported overlay schema_version: {overlay.get('schema_version')!r}")
    cand = copy.deepcopy(baseline)
    applied: list[str] = []
    for key, op_tag in (("items", "item"), ("garments", "garment")):
        for name, flags in (overlay.get(key) or {}).items():
            target = cand.setdefault(key, {})
            prefix = "~" if name in target else "+"
            target[name] = list(flags)
            applied.append(f"{prefix}{op_tag}:{name}")
    for key, op_tag in (("soft_clauses", "soft"), ("hard_axioms", "hard")):
        bucket = cand.setdefault(key, [])
        index_by_id = {entry.get("id"): idx for idx, entry in enumerate(bucket)}
        for spec in overlay.get(key) or []:
            cid = spec.get("id")
            if cid in index_by_id:
                bucket[index_by_id[cid]] = copy.deepcopy(spec)
                applied.append(f"~{op_tag}:{cid}")
            else:
                index_by_id[cid] = len(bucket)
                bucket.append(copy.deepcopy(spec))
                applied.append(f"+{op_tag}:{cid}")
    return cand, applied


def gate1_schema(pack: dict) -> tuple[bool, list[str]]:
    errs: list[str] = []
    if pack.get("schema_version") != 1:
        errs.append(f"unsupported schema_version: {pack.get('schema_version')!r}")
    for item, flags in (pack.get("items") or {}).items():
        for f in flags:
            if f not in OBJECT_TRAITS:
                errs.append(f"item '{item}': unknown flag '{f}'")
    for g, flags in (pack.get("garments") or {}).items():
        for f in flags:
            if f not in GARMENT_TRAITS:
                errs.append(f"garment '{g}': unknown flag '{f}'")
    seen_ax: set[str] = set()
    for ax in pack.get("hard_axioms") or []:
        aid = ax.get("id", "")
        if not aid or aid in seen_ax:
            errs.append(f"missing/duplicate hard_axiom id '{aid}'")
        seen_ax.add(aid)
        if ax.get("tier") not in AXIOM_TIERS:
            errs.append(f"{aid}: invalid tier {ax.get('tier')!r}")
        validate_expr(ax.get("forbid"), errs, f"hard_axiom.{aid}")
    seen_cl: set[str] = set()
    for cl in pack.get("soft_clauses") or []:
        cid = cl.get("id", "")
        if not cid or cid in seen_cl:
            errs.append(f"missing/duplicate soft_clause id '{cid}'")
        seen_cl.add(cid)
        w = cl.get("weight_ml")
        if not isinstance(w, int) or not (-8000 <= w <= 8000):
            errs.append(f"{cid}: weight_ml out of bounds [-8000, 8000]: {w!r}")
        validate_expr(cl.get("when"), errs, f"soft_clause.{cid}")
    return (len(errs) == 0, errs)


def gate2_repairs(pack: dict) -> tuple[bool, list[str]]:
    errs: list[str] = []
    for ax in pack.get("hard_axioms") or []:
        aid = ax.get("id", "?")
        repairs = ax.get("repairs") or []
        if not repairs:
            errs.append(f"{aid}: missing repair directives")
        for raw in repairs:
            verb = str(raw).split(":", 1)[0]
            if verb not in REPAIR_VERBS:
                errs.append(f"{aid}: unknown repair verb '{verb}' in '{raw}'")
    return (len(errs) == 0, errs)


def gate5_replay(baseline: dict, candidate: dict, trace_dir: pathlib.Path | None) -> tuple[bool, dict]:
    if trace_dir is None or not trace_dir.exists():
        return (True, {"skipped": True, "reason": "no --traces path provided"})
    files = sorted(trace_dir.rglob("*commonsense*.jsonl")) if trace_dir.is_dir() else [trace_dir]
    rows = base_hits = cand_hits = soft_shifted = 0
    for fp in files:
        for ln in fp.read_text(encoding="utf-8", errors="replace").splitlines():
            ln = ln.strip()
            if not ln:
                continue
            row = json.loads(ln)
            rows += 1
            if any(eval_expr_on_tuple(a["forbid"], row) for a in baseline.get("hard_axioms", [])):
                base_hits += 1
            if any(eval_expr_on_tuple(a["forbid"], row) for a in candidate.get("hard_axioms", [])):
                cand_hits += 1
            be = sum(c["weight_ml"] for c in baseline.get("soft_clauses", []) if eval_expr_on_tuple(c["when"], row))
            ce = sum(c["weight_ml"] for c in candidate.get("soft_clauses", []) if eval_expr_on_tuple(c["when"], row))
            if be != ce:
                soft_shifted += 1
    return (
        cand_hits <= base_hits,
        {"files": len(files), "rows": rows, "base_hard_hits": base_hits, "cand_hard_hits": cand_hits, "soft_shifted_rows": soft_shifted},
    )


def sha16(obj: dict) -> str:
    raw = json.dumps(obj, sort_keys=True, separators=(",", ":")).encode("utf-8")
    return hashlib.sha256(raw).hexdigest()[:16]


def main() -> int:
    ap = argparse.ArgumentParser(description="6-gate offline shadow validator for Report 12 Phase P3.")
    ap.add_argument("--repo", type=pathlib.Path, default=pathlib.Path("."))
    ap.add_argument("--pack", type=pathlib.Path, default=pathlib.Path("assets/rules/commonsense_v1.json"))
    ap.add_argument("--patch", type=pathlib.Path, default=None, help="Optional proposed_patch.json from slm_trace_critic.py")
    ap.add_argument("--overlay", type=pathlib.Path, action="append", default=[], help="Optional commonsense overlay JSON merged in memory (repeatable)")
    ap.add_argument("--traces", type=pathlib.Path, default=None, help="Optional JSONL trace file or directory for Gate 5 replay")
    ap.add_argument("--skip-cargo", action="store_true", help="Skip Gate 4 cargo test invocation")
    ap.add_argument("--out", type=pathlib.Path, default=None, help="Optional JSON report path")
    args = ap.parse_args()

    baseline_path = args.pack if args.pack.is_absolute() else args.repo / args.pack
    baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    applied: list[str] = []
    candidate = baseline
    if args.patch:
        patch = json.loads(args.patch.read_text(encoding="utf-8"))
        candidate, patch_ops = apply_patch(candidate, patch)
        applied.extend(patch_ops)
    for ov_arg in args.overlay:
        ov_path = ov_arg if ov_arg.is_absolute() else args.repo / ov_arg
        overlay = json.loads(ov_path.read_text(encoding="utf-8"))
        candidate, ov_ops = apply_overlay(candidate, overlay)
        applied.extend(ov_ops)

    g1_ok, g1_err = gate1_schema(candidate)
    g2_ok, g2_err = gate2_repairs(candidate)
    g3_info = {
        "baseline_sha16": sha16(baseline),
        "candidate_sha16": sha16(candidate),
        "applied_ops": applied,
        "hard_axioms": len(candidate.get("hard_axioms", [])),
        "soft_clauses": len(candidate.get("soft_clauses", [])),
    }
    if args.skip_cargo:
        g4_ok, g4_info = True, {"skipped": True}
    else:
        env = os.environ.copy()
        cargo_bin = str(pathlib.Path.home() / ".cargo" / "bin")
        env["PATH"] = cargo_bin + os.pathsep + env.get("PATH", "")
        env["RUST_MIN_STACK"] = "8388608"
        r = subprocess.run(
            ["cargo", "test", "-p", "sandbox_world", "--lib", "--locked", "-j", "8", "--", "commonsense::"],
            cwd=str(args.repo), env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True,
        )
        g4_ok = r.returncode == 0
        tail = [ln for ln in (r.stdout + "\n" + r.stderr).splitlines() if "test result:" in ln]
        g4_info = {"rc": r.returncode, "summary": tail[-1] if tail else ""}

    g5_ok, g5_info = gate5_replay(baseline, candidate, args.traces)

    atlas = args.repo / "local" / "cache" / "atlas-42-v215.bin"
    if atlas.exists():
        h = hashlib.sha256(atlas.read_bytes()).hexdigest()[:16]
        g6_ok, g6_info = (h == EXPECTED_ATLAS_PREFIX, {"sha16": h, "expected": EXPECTED_ATLAS_PREFIX})
    else:
        g6_ok, g6_info = True, {"skipped": True, "reason": "atlas-42-v215.bin cache absent"}

    gates = {
        "G1_schema_vocab_bounds": {"ok": g1_ok, "errors": g1_err},
        "G2_repair_completeness": {"ok": g2_ok, "errors": g2_err},
        "G3_content_hash_diff": {"ok": True, **g3_info},
        "G4_rust_counterfactual_tests": {"ok": g4_ok, **g4_info},
        "G5_trace_replay_non_regression": {"ok": g5_ok, **g5_info},
        "G6_v215_atlas_determinism": {"ok": g6_ok, **g6_info},
    }
    all_ok = all(v["ok"] for v in gates.values())
    report = {"all_ok": all_ok, "gates": gates}
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    for k, v in gates.items():
        print(f"[{'PASS' if v['ok'] else 'FAIL'}] {k}: {json.dumps(v)}")
    print(f"SHADOW_GATE_OK={all_ok}")
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
