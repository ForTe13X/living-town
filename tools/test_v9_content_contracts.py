#!/usr/bin/env python3
"""Pure-stdlib contract tests for Report 17 v9 sample packs and v9c commonsense overlays.

Designed to run completely offline without invoking Cargo or Vulkan while validating strict parity
against the Rust source definitions in `worldgen` and `sandbox_world`.
"""
from __future__ import annotations

import copy
import json
import pathlib
import re
import subprocess
import sys
import unittest
from dataclasses import dataclass

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
REPO_DIR = TOOLS_DIR.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import shadow_gate_commonsense as sg  # noqa: E402

V9_SPACE_TRAITS = {
    "LIVE_MUSIC",
    "STAGE_VIEW",
    "DANCE_FLOOR",
    "DRIVE_THRU",
    "MOBILE_VENDOR",
    "OUTDOOR_PATIO",
    "POOL_SPA",
    "VALET_ARRIVAL",
    "LATE_NIGHT",
    "DRESS_SMART",
}


@dataclass(frozen=True)
class RonIdent:
    name: str


@dataclass(frozen=True)
class RonStruct:
    name: str
    fields: dict[str, object]


_TOKEN_RE = re.compile(
    r"""
    \s+
    | //[^\n]*
    | "(?P<str>(?:\\.|[^"\\])*)"
    | (?P<num>-?\d+(?:\.\d+)?)
    | (?P<ident>[A-Za-z_][A-Za-z0-9_]*)
    | (?P<punct>[\[\]\(\)\{:,])
    """,
    re.X,
)


def parse_ron(text: str) -> object:
    tokens: list[tuple[str, str]] = []
    pos = 0
    n = len(text)
    while pos < n:
        m = _TOKEN_RE.match(text, pos)
        if not m:
            snippet = text[pos : pos + 32].replace("\n", "\\n")
            raise ValueError(f"unexpected RON token at byte {pos}: {snippet!r}")
        pos = m.end()
        if m.lastgroup:
            tokens.append((m.lastgroup, m.group(m.lastgroup)))

    idx = 0

    def peek() -> tuple[str, str]:
        if idx >= len(tokens):
            raise ValueError("unexpected end of RON input")
        return tokens[idx]

    def consume(expected: str | None = None) -> tuple[str, str]:
        nonlocal idx
        tok = peek()
        if expected is not None and tok[1] != expected:
            raise ValueError(f"expected {expected!r}, got {tok!r} at token {idx}")
        idx += 1
        return tok

    def parse_val() -> object:
        kind, val = peek()
        if kind == "str":
            consume()
            return json.loads(f'"{val}"')
        if kind == "num":
            consume()
            return float(val) if "." in val else int(val)
        if kind == "ident":
            consume()
            if val == "true":
                return True
            if val == "false":
                return False
            if idx < len(tokens) and tokens[idx] == ("punct", "("):
                consume("(")
                fields: dict[str, object] = {}
                while peek()[1] != ")":
                    fk, fname = consume()
                    if fk != "ident":
                        raise ValueError(f"expected field name in {val}, got {fname!r}")
                    if fname in fields:
                        raise ValueError(f"duplicate field '{fname}' in {val}")
                    consume(":")
                    fields[fname] = parse_val()
                    if peek()[1] == ",":
                        consume(",")
                consume(")")
                return RonStruct(val, fields)
            return RonIdent(val)
        if val == "[":
            consume("[")
            items: list[object] = []
            while peek()[1] != "]":
                items.append(parse_val())
                if peek()[1] == ",":
                    consume(",")
            consume("]")
            return items
        if val == "(":
            consume("(")
            items_t: list[object] = []
            while peek()[1] != ")":
                items_t.append(parse_val())
                if peek()[1] == ",":
                    consume(",")
            consume(")")
            return tuple(items_t)
        raise ValueError(f"unexpected token {(kind, val)!r}")

    result = parse_val()
    if idx != len(tokens):
        raise ValueError(f"trailing RON token {tokens[idx]!r}")
    return result


def parse_rust_enum_variants(src: str, enum_name: str, *, unit_only: bool = False) -> set[str]:
    m = re.search(rf"pub enum {enum_name}\s*\{{([^}}]+)\}}", src, re.S)
    if not m:
        raise AssertionError(f"could not find pub enum {enum_name}")
    out: set[str] = set()
    for raw in m.group(1).splitlines():
        line = re.sub(r"//.*", "", raw).strip()
        if not line or line.startswith("#["):
            continue
        if unit_only:
            vm = re.match(r"^([A-Za-z_][A-Za-z0-9_]*)\s*,$", line)
        else:
            vm = re.match(r"^([A-Za-z_][A-Za-z0-9_]*)\b", line)
        if vm:
            out.add(vm.group(1))
    return out


def parse_rust_struct_fields(src: str, struct_name: str) -> tuple[set[str], set[str]]:
    m = re.search(rf"pub struct {struct_name}\s*\{{([^}}]+)\}}", src, re.S)
    if not m:
        raise AssertionError(f"could not find pub struct {struct_name}")
    required: set[str] = set()
    optional: set[str] = set()
    next_default = False
    for raw in m.group(1).splitlines():
        line = re.sub(r"//.*", "", raw).strip()
        if not line:
            continue
        if "#[serde(default)]" in line:
            next_default = True
            continue
        if line.startswith("#["):
            continue
        fm = re.match(r"^pub\s+([A-Za-z_][A-Za-z0-9_]*)\s*:", line)
        if fm:
            (optional if next_default else required).add(fm.group(1))
            next_default = False
    return required, optional


def parse_trait_table(src: str, impl_type: str) -> set[str]:
    m = re.search(
        rf"impl {impl_type}\s*\{{.*?pub const TABLE:\s*&\[\(&str,\s*u\d+\)\]\s*=\s*&\[([^\]]+)\]",
        src,
        re.S,
    )
    if not m:
        raise AssertionError(f"could not find {impl_type}::TABLE")
    return set(re.findall(r'\("([^"]+)"', m.group(1)))


def camel_to_snake(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def wcag_contrast(rgb_a: tuple[float, float, float], rgb_b: tuple[float, float, float]) -> float:
    def rel_lum(rgb: tuple[float, float, float]) -> float:
        lin = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb]
        return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]

    la, lb = sorted((rel_lum(rgb_a), rel_lum(rgb_b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def collect_space_traits(expr: object, acc: set[str]) -> None:
    if isinstance(expr, dict):
        for k, v in expr.items():
            if k == "space_has" and isinstance(v, str):
                acc.add(v)
            else:
                collect_space_traits(v, acc)
    elif isinstance(expr, list):
        for item in expr:
            collect_space_traits(item, acc)


def load_pack_dir(pack_dir: pathlib.Path) -> tuple[RonStruct, list[RonStruct], list[RonStruct], list[RonStruct]]:
    manifest = parse_ron((pack_dir / "pack.ron").read_text(encoding="utf-8"))
    assert isinstance(manifest, RonStruct) and manifest.name == "ExtensionPackManifest"
    tiers = parse_ron((pack_dir / "tiers.ron").read_text(encoding="utf-8"))
    themes = parse_ron((pack_dir / "themes.ron").read_text(encoding="utf-8"))
    modules = parse_ron((pack_dir / "modules.ron").read_text(encoding="utf-8"))
    assert isinstance(tiers, list) and isinstance(themes, list) and isinstance(modules, list)
    return manifest, tiers, themes, modules


class ShadowGateAndOverlayTests(unittest.TestCase):
    def test_shadow_gate_vocab_matches_rust(self) -> None:
        traits_src = (REPO_DIR / "crates/sandbox_world/src/commonsense/traits.rs").read_text(encoding="utf-8")
        vm_src = (REPO_DIR / "crates/sandbox_world/src/commonsense/vm.rs").read_text(encoding="utf-8")
        self.assertEqual(sg.OBJECT_TRAITS, parse_trait_table(traits_src, "ObjectTraits"))
        self.assertEqual(sg.SPACE_TRAITS, parse_trait_table(traits_src, "SpaceTraits"))
        self.assertEqual(sg.GARMENT_TRAITS, parse_trait_table(traits_src, "GarmentTraits"))
        self.assertEqual(sg.ACTION_CLASSES, parse_rust_enum_variants(traits_src, "ActionClass"))
        rust_bool_leaves = {
            camel_to_snake(v) for v in parse_rust_enum_variants(vm_src, "RuleExpr", unit_only=True)
        }
        self.assertEqual(sg.BOOL_LEAVES, rust_bool_leaves)

    def test_frozen_commonsense_baseline_unchanged(self) -> None:
        baseline = json.loads((REPO_DIR / "assets/rules/commonsense_v1.json").read_text(encoding="utf-8"))
        self.assertEqual(sg.sha16(baseline), "ebd7013af9c61d36")
        g1_ok, g1_err = sg.gate1_schema(baseline)
        g2_ok, g2_err = sg.gate2_repairs(baseline)
        self.assertTrue(g1_ok, g1_err)
        self.assertTrue(g2_ok, g2_err)

    def test_v9c_overlay_schema_and_bit_coverage(self) -> None:
        baseline = json.loads((REPO_DIR / "assets/rules/commonsense_v1.json").read_text(encoding="utf-8"))
        snapshot = copy.deepcopy(baseline)
        overlay = json.loads(
            (REPO_DIR / "assets/rules/overlays/modular_variants_v9c.json").read_text(encoding="utf-8")
        )
        self.assertEqual(overlay["extends_pack"], baseline["pack_id"])
        self.assertEqual(overlay.get("hard_axioms"), [])
        overlay_ids = [c["id"] for c in overlay["soft_clauses"]]
        self.assertEqual(len(overlay_ids), len(set(overlay_ids)))

        merged, ops = sg.apply_overlay(baseline, overlay)
        self.assertEqual(baseline, snapshot)
        self.assertEqual(len(ops), len(overlay_ids))
        self.assertEqual(len(merged["hard_axioms"]), len(baseline["hard_axioms"]))
        self.assertEqual(len(merged["soft_clauses"]), len(baseline["soft_clauses"]) + len(overlay_ids))
        g1_ok, g1_err = sg.gate1_schema(merged)
        g2_ok, g2_err = sg.gate2_repairs(merged)
        self.assertTrue(g1_ok, g1_err)
        self.assertTrue(g2_ok, g2_err)

        covered: set[str] = set()
        for clause in overlay["soft_clauses"]:
            collect_space_traits(clause["when"], covered)
        self.assertTrue(V9_SPACE_TRAITS.issubset(covered), f"missing bits: {V9_SPACE_TRAITS - covered}")

    def test_v9c_overlay_counterfactual_polarities(self) -> None:
        overlay = json.loads(
            (REPO_DIR / "assets/rules/overlays/modular_variants_v9c.json").read_text(encoding="utf-8")
        )

        def score(row: dict) -> int:
            return sum(c["weight_ml"] for c in overlay["soft_clauses"] if sg.eval_expr_on_tuple(c["when"], row))

        self.assertGreater(
            score({"space_traits": ["DRESS_SMART"], "garment_traits": ["FORMAL_GRADE"], "venue_open_now": True}),
            score({"space_traits": ["DRESS_SMART"], "garment_traits": ["ATHLETIC_FLEX"], "venue_open_now": True}),
        )
        self.assertLess(
            score({"space_traits": ["OUTDOOR_PATIO"], "weather": "rain"}),
            score({"space_traits": ["OUTDOOR_PATIO", "OVERHEAD_SHELTER"], "weather": "rain"}),
        )
        self.assertLess(
            score({"space_traits": ["OUTDOOR_PATIO"], "temp_bucket": "cold"}),
            score({"space_traits": ["OUTDOOR_PATIO"], "temp_bucket": "cold", "garment_traits": ["INSULATED"]}),
        )
        self.assertGreater(
            score({
                "space_traits": ["MOBILE_VENDOR"],
                "action": "EatMeal",
                "object_traits": ["HANDHELD_EDIBLE"],
                "venue_open_now": True,
                "weather": "clear",
            }),
            score({
                "space_traits": ["MOBILE_VENDOR"],
                "action": "EatMeal",
                "object_traits": ["HANDHELD_EDIBLE"],
                "venue_open_now": True,
                "weather": "rain",
            }),
        )
        self.assertGreater(
            score({
                "space_traits": ["DRIVE_THRU"],
                "action": "EatMeal",
                "object_traits": ["HANDHELD_EDIBLE"],
                "venue_open_now": True,
            }),
            0,
        )
        self.assertGreater(
            score({"space_traits": ["LIVE_MUSIC", "STAGE_VIEW"], "action": "LeisureActivity", "venue_open_now": True}),
            0,
        )
        self.assertGreater(
            score({
                "space_traits": ["DANCE_FLOOR"],
                "action": "LeisureActivity",
                "has_friend_present": True,
                "venue_open_now": True,
            }),
            score({
                "space_traits": ["DANCE_FLOOR"],
                "action": "LeisureActivity",
                "has_friend_present": False,
                "venue_open_now": True,
            }),
        )
        self.assertLess(
            score({"space_traits": ["POOL_SPA"], "temp_bucket": "cool"}),
            score({"space_traits": ["POOL_SPA", "ENCLOSED_INDOOR"], "temp_bucket": "cool"}),
        )
        self.assertGreater(
            score({"space_traits": ["VALET_ARRIVAL"], "garment_traits": ["FORMAL_GRADE"], "venue_open_now": True}),
            0,
        )
        self.assertGreater(
            score({"space_traits": ["LATE_NIGHT"], "hour": 23, "action": "LeisureActivity", "venue_open_now": True}),
            score({
                "space_traits": ["LATE_NIGHT"],
                "hour": 23,
                "action": "LeisureActivity",
                "venue_open_now": True,
                "actor_is_youth": True,
            }),
        )
        self.assertGreater(
            score({"space_traits": ["LATE_NIGHT"], "hour": 23, "actor_is_youth": True, "has_household_bond": True}),
            score({"space_traits": ["LATE_NIGHT"], "hour": 23, "actor_is_youth": True, "has_household_bond": False}),
        )


class ExtensionSamplePackContractTests(unittest.TestCase):
    def test_extension_packs_strict_ron_schema_and_resolution(self) -> None:
        mv_src = (REPO_DIR / "crates/worldgen/src/regional/modular_variants.rs").read_text(encoding="utf-8")
        up_src = (REPO_DIR / "crates/worldgen/src/regional/urban_planning.rs").read_text(encoding="utf-8")

        struct_schemas = {
            name: parse_rust_struct_fields(mv_src, name)
            for name in (
                "ExtensionPackManifest",
                "TierSpec",
                "ThemeSpec",
                "ModuleSpec",
                "VariantPalette",
                "ModuleFixtureBinding",
            )
        }
        enums = {
            "BuildingTypology": parse_rust_enum_variants(mv_src, "BuildingTypology"),
            "ShellKind": parse_rust_enum_variants(mv_src, "ShellKind"),
            "AwningStyle": parse_rust_enum_variants(mv_src, "AwningStyle"),
            "ModuleSlotKind": parse_rust_enum_variants(mv_src, "ModuleSlotKind"),
            "ModulePainterKind": parse_rust_enum_variants(mv_src, "ModulePainterKind"),
            "VariantSurfaceHint": parse_rust_enum_variants(mv_src, "VariantSurfaceHint"),
            "EconomicBase": parse_rust_enum_variants(up_src, "EconomicBase"),
        }
        m_traits = re.search(r"KNOWN_SPACE_TRAITS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", mv_src, re.S)
        assert m_traits is not None
        known_traits = set(re.findall(r'"([^"]+)"', m_traits.group(1)))

        def check_struct(node: object, expected_name: str, ctx: str) -> dict[str, object]:
            self.assertIsInstance(node, RonStruct, ctx)
            assert isinstance(node, RonStruct)
            self.assertEqual(node.name, expected_name, ctx)
            req, opt = struct_schemas[expected_name]
            keys = set(node.fields)
            self.assertEqual(req - keys, set(), f"{ctx}: missing required fields {req - keys}")
            self.assertEqual(keys - (req | opt), set(), f"{ctx}: unknown fields {keys - (req | opt)}")
            return node.fields

        core_dir = REPO_DIR / "assets/worldgen/extensions/core"
        sample_dir = REPO_DIR / "assets/worldgen/extension_samples/street_culture"

        pack_ids: list[str] = []
        tiers: dict[str, dict[str, object]] = {}
        themes: dict[str, dict[str, object]] = {}
        modules: dict[str, dict[str, object]] = {}
        core_non_dining_tiers: set[str] = set()
        core_non_dining_themes: set[str] = set()

        for is_sample, pdir in ((False, core_dir), (True, sample_dir)):
            manifest_node, tier_nodes, theme_nodes, mod_nodes = load_pack_dir(pdir)
            mf = check_struct(manifest_node, "ExtensionPackManifest", str(pdir))
            self.assertEqual(mf["schema_version"], 1)
            for dep in mf.get("depends_on", []):
                self.assertIn(dep, pack_ids, f"{mf['pack_id']} missing dep {dep}")
            pack_ids.append(str(mf["pack_id"]))

            seen_ids: set[str] = set()
            for tn in tier_nodes:
                tf = check_struct(tn, "TierSpec", f"{mf['pack_id']}/tiers.ron")
                tid = str(tf["id"])
                self.assertNotIn(tid, seen_ids)
                seen_ids.add(tid)
                self.assertIn(tf["typology"].name, enums["BuildingTypology"])
                self.assertIn(tf["shell"].name, enums["ShellKind"])
                fw, fd = tf["footprint_m"]
                self.assertGreaterEqual(fw, 4)
                self.assertGreaterEqual(fd, 4)
                s0, s1 = tf["storeys"]
                self.assertTrue(1 <= s0 <= s1)
                self.assertTrue(1 <= tf["price_tier"] <= 5)
                o0, o1 = tf["open_window_min"]
                self.assertTrue(0 <= o0 <= 1440 and 0 <= o1 <= 1440)
                for sl in tf["required_slots"] + tf.get("optional_slots", []):
                    self.assertIn(sl.name, enums["ModuleSlotKind"])
                for tr in tf.get("granted_traits", []):
                    self.assertIn(tr, known_traits)
                tiers[tid] = tf
                if not is_sample and tf["typology"].name != "Dining":
                    core_non_dining_tiers.add(tid)

            seen_ids.clear()
            for thn in theme_nodes:
                thf = check_struct(thn, "ThemeSpec", f"{mf['pack_id']}/themes.ron")
                thid = str(thf["id"])
                self.assertNotIn(thid, seen_ids)
                seen_ids.add(thid)
                typs = [t.name for t in thf["typologies"]]
                self.assertTrue(typs)
                for tname in typs:
                    self.assertIn(tname, enums["BuildingTypology"])
                self.assertIn(thf["awning"].name, enums["AwningStyle"])
                for eb, mult in thf.get("economic_bias", []):
                    self.assertIn(eb.name, enums["EconomicBase"])
                    self.assertGreater(mult, 0.0)
                pal = check_struct(thf["palette"], "VariantPalette", thid)
                for cname, val in pal.items():
                    if cname.endswith("_surface"):
                        self.assertIn(val.name, enums["VariantSurfaceHint"], f"{thid}.{cname}")
                    else:
                        self.assertEqual(len(val), 3, f"{thid}.{cname}")
                        self.assertTrue(all(0.0 <= float(c) <= 1.0 for c in val), f"{thid}.{cname}={val}")
                if is_sample:
                    self.assertGreaterEqual(
                        wcag_contrast(pal["sign_bg"], pal["sign_ink"]),
                        4.5,
                        f"{thid}: sign_bg vs sign_ink below WCAG AA 4.5:1",
                    )
                for tr in thf.get("granted_traits", []):
                    self.assertIn(tr, known_traits)
                themes[thid] = thf
                if not is_sample and "Dining" not in typs:
                    core_non_dining_themes.add(thid)

            seen_ids.clear()
            for mn in mod_nodes:
                mf_d = check_struct(mn, "ModuleSpec", f"{mf['pack_id']}/modules.ron")
                mid = str(mf_d["id"])
                self.assertNotIn(mid, seen_ids)
                seen_ids.add(mid)
                self.assertIn(mf_d["slot"].name, enums["ModuleSlotKind"])
                self.assertIn(mf_d["painter"].name, enums["ModulePainterKind"])
                mw, md = mf_d["min_footprint_m"]
                self.assertGreater(mw, 0.0)
                self.assertGreater(md, 0.0)
                for fb in mf_d.get("fixture_bindings", []):
                    fbf = check_struct(fb, "ModuleFixtureBinding", mid)
                    model = str(fbf["model"])
                    self.assertTrue((REPO_DIR / "assets" / model).is_file(), f"{mid}: missing {model}")
                    if is_sample:
                        lx, lz = fbf["local_xz"]
                        self.assertTrue(0.0 <= lx <= mw and 0.0 <= lz <= md, f"{mid}: {fbf['local_xz']} outside {(mw, md)}")
                for tr in mf_d.get("granted_traits", []):
                    self.assertIn(tr, known_traits)
                modules[mid] = mf_d

        # Cross-typology isolation: sample pack only extends Dining.
        self.assertEqual(
            {tid for tid, tf in tiers.items() if tf["typology"].name != "Dining"},
            core_non_dining_tiers,
        )
        self.assertEqual(
            {thid for thid, thf in themes.items() if "Dining" not in [t.name for t in thf["typologies"]]},
            core_non_dining_themes,
        )

        # Every tier + compatible theme combination resolves all required slots (mirrors Rust assemble_modules).
        for tid, tf in tiers.items():
            wl_matches = [
                thid
                for thid, thf in themes.items()
                if tf["typology"].name in [t.name for t in thf["typologies"]]
                and (not thf.get("tier_whitelist") or tid in thf["tier_whitelist"])
            ]
            self.assertTrue(wl_matches, f"{tid}: no compatible theme")
            fw, fd = tf["footprint_m"]
            for thid in wl_matches:
                thf = themes[thid]
                chosen: list[dict[str, object]] = []
                used_tags: set[str] = set()
                req_tags = tf.get("required_module_tags", [])
                for idx, slot in enumerate(tf["required_slots"]):
                    rtag = req_tags[idx] if idx < len(req_tags) else None

                    def ok(mod: dict[str, object]) -> bool:
                        mw, md = mod["min_footprint_m"]
                        mtags = set(mod.get("tags", []))
                        mincompat = set(mod.get("incompatible_tags", []))
                        return (
                            mod["slot"].name == slot.name
                            and fw >= mw
                            and fd >= md
                            and (rtag is None or rtag in mtags)
                            and mincompat.isdisjoint(used_tags)
                            and all(set(prev.get("incompatible_tags", [])).isdisjoint(mtags) for prev in chosen)
                        )

                    pick = next((modules[p] for p in thf.get("preferred_modules", []) if p in modules and ok(modules[p])), None)
                    if pick is None:
                        pick = next((modules[k] for k in sorted(modules) if ok(modules[k])), None)
                    self.assertIsNotNone(pick, f"{tid} x {thid}: missing module for slot {slot.name} tag {rtag}")
                    assert pick is not None
                    chosen.append(pick)
                    used_tags.update(pick.get("tags", []))

    def test_audit_extension_packs_default_and_sample(self) -> None:
        script = str(TOOLS_DIR / "audit_extension_packs.py")
        base = subprocess.run([sys.executable, script], cwd=str(REPO_DIR), capture_output=True, text=True, check=False)
        self.assertEqual(base.returncode, 0, base.stdout + base.stderr)
        self.assertIn("EXTENSION_PACK_AUDIT_OK packs=1 ", base.stdout)

        with_sample = subprocess.run(
            [sys.executable, script, str(REPO_DIR / "assets/worldgen/extension_samples")],
            cwd=str(REPO_DIR),
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(with_sample.returncode, 0, with_sample.stdout + with_sample.stderr)
        self.assertIn("EXTENSION_PACK_AUDIT_OK packs=2 ", with_sample.stdout)


if __name__ == "__main__":
    unittest.main()
