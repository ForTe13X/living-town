#!/usr/bin/env python3
"""Audit Report 17 modular building variant extension packs (v9b).

Checks every directory containing `pack.ron` under `assets/worldgen/extensions/`
(plus any extra roots passed on argv):
  1. Unique `pack_id` and acyclic `depends_on` graph.
  2. Unique `TierSpec`, `ThemeSpec`, and `ModuleSpec` IDs per pack.
  3. Palette RGB components within `[0.0, 1.0]`.
  4. `open_window_min` bounds within `0..=1440`.
  5. Every `granted_traits` flag exists in the canonical `SpaceTraits` contract.
  6. Any declared `model` / `.glb` fixture path exists on disk and appears in
     `assets/kits/fixture_catalog.json` when cataloged under `fixtures/`.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

def load_known_traits(repo: Path) -> set[str]:
    src = (repo / "crates" / "worldgen" / "src" / "regional" / "modular_variants.rs").read_text(
        encoding="utf-8"
    )
    m = re.search(r"KNOWN_SPACE_TRAITS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", src, re.S)
    if not m:
        raise RuntimeError("cannot locate KNOWN_SPACE_TRAITS in modular_variants.rs")
    return set(re.findall(r'"([^"]+)"', m.group(1)))


def find_packs(roots: list[Path]) -> list[Path]:
    found: list[Path] = []
    for root in roots:
        if not root.exists():
            continue
        if (root / "pack.ron").is_file():
            found.append(root)
            continue
        for child in sorted(root.iterdir()):
            if child.is_dir() and (child / "pack.ron").is_file():
                found.append(child)
    return found


def check_unique_ids(text: str, label: str, errors: list[str]) -> int:
    ids = re.findall(r'\bid\s*:\s*"([^"]+)"', text)
    seen: set[str] = set()
    for item in ids:
        if item in seen:
            errors.append(f"{label}: duplicate id '{item}'")
        seen.add(item)
    return len(ids)


def check_rgb_bounds(text: str, label: str, errors: list[str]) -> int:
    fields = (
        "wall_primary",
        "wall_trim",
        "accent",
        "roof",
        "floor",
        "seat_upholstery",
        "awning_a",
        "awning_b",
        "sign_bg",
        "sign_ink",
        "window_glow",
    )
    count = 0
    for field in fields:
        for m in re.finditer(
            rf"\b{field}\s*:\s*\(\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*\)",
            text,
        ):
            count += 1
            vals = [float(m.group(i)) for i in (1, 2, 3)]
            if any(v < 0.0 or v > 1.0 for v in vals):
                errors.append(f"{label}: {field}={vals} out of [0.0, 1.0]")
    return count


def main() -> int:
    repo = Path(__file__).resolve().parent.parent
    known_traits = load_known_traits(repo)
    roots = [repo / "assets" / "worldgen" / "extensions"]
    roots.extend(Path(arg) for arg in sys.argv[1:])
    pack_dirs = find_packs(roots)
    if not pack_dirs:
        print("FAIL: no extension packs found")
        return 1

    catalog_path = repo / "assets" / "kits" / "fixture_catalog.json"
    catalog_models: set[str] = set()
    if catalog_path.is_file():
        data = json.loads(catalog_path.read_text(encoding="utf-8"))
        raw_text = json.dumps(data)
        catalog_models = set(re.findall(r'[\w./-]+\.glb', raw_text))

    errors: list[str] = []
    deps: dict[str, list[str]] = {}
    totals = {"packs": 0, "tiers": 0, "themes": 0, "modules": 0, "rgb": 0, "glbs": 0}

    for pdir in pack_dirs:
        manifest = (pdir / "pack.ron").read_text(encoding="utf-8")
        m_id = re.search(r'\bpack_id\s*:\s*"([^"]+)"', manifest)
        if not m_id:
            errors.append(f"{pdir}: missing pack_id")
            continue
        pid = m_id.group(1)
        if pid in deps:
            errors.append(f"{pdir}: duplicate pack_id '{pid}'")
            continue
        m_dep = re.search(r"\bdepends_on\s*:\s*\[([^\]]*)\]", manifest, re.S)
        deps[pid] = re.findall(r'"([^"]+)"', m_dep.group(1)) if m_dep else []
        totals["packs"] += 1

        tiers_p = pdir / "tiers.ron"
        if tiers_p.is_file():
            txt = tiers_p.read_text(encoding="utf-8")
            totals["tiers"] += check_unique_ids(txt, f"{pid}/tiers.ron", errors)
            for m in re.finditer(r"\bopen_window_min\s*:\s*\(\s*(\d+)\s*,\s*(\d+)\s*\)", txt):
                a, b = int(m.group(1)), int(m.group(2))
                if a > 1440 or b > 1440:
                    errors.append(f"{pid}/tiers.ron: invalid open_window_min ({a}, {b})")

        themes_p = pdir / "themes.ron"
        if themes_p.is_file():
            txt = themes_p.read_text(encoding="utf-8")
            totals["themes"] += check_unique_ids(txt, f"{pid}/themes.ron", errors)
            totals["rgb"] += check_rgb_bounds(txt, f"{pid}/themes.ron", errors)

        mods_p = pdir / "modules.ron"
        if mods_p.is_file():
            txt = mods_p.read_text(encoding="utf-8")
            totals["modules"] += check_unique_ids(txt, f"{pid}/modules.ron", errors)
            for m in re.finditer(r"\bgranted_traits\s*:\s*\[([^\]]*)\]", txt, re.S):
                for tr in re.findall(r'"([^"]+)"', m.group(1)):
                    if tr not in known_traits:
                        errors.append(f"{pid}/modules.ron: unknown SpaceTraits '{tr}'")
            for glb in re.findall(r'"([^"]+\.glb)"', txt):
                totals["glbs"] += 1
                if not (repo / "assets" / glb).is_file() and not (repo / glb).is_file():
                    errors.append(f"{pid}/modules.ron: missing GLB asset '{glb}'")
                elif catalog_models and "fixtures/" in glb and glb not in catalog_models and Path(glb).name not in {Path(c).name for c in catalog_models}:
                    errors.append(f"{pid}/modules.ron: fixture '{glb}' missing from fixture_catalog.json")

    # Verify dependency presence and acyclicity via DFS.
    state: dict[str, int] = {}

    def dfs(node: str) -> None:
        state[node] = 1
        for dep in deps.get(node, []):
            if dep not in deps:
                errors.append(f"pack '{node}': missing dependency '{dep}'")
            elif state.get(dep) == 1:
                errors.append(f"dependency cycle detected at '{node}' -> '{dep}'")
            elif state.get(dep, 0) == 0:
                dfs(dep)
        state[node] = 2

    for pid in sorted(deps):
        if state.get(pid, 0) == 0:
            dfs(pid)

    if errors:
        for err in errors:
            print(f"ERROR: {err}")
        print(f"EXTENSION_PACK_AUDIT_FAIL errors={len(errors)}")
        return 1

    print(
        f"EXTENSION_PACK_AUDIT_OK packs={totals['packs']} tiers={totals['tiers']} "
        f"themes={totals['themes']} modules={totals['modules']} rgb_checked={totals['rgb']} "
        f"glbs_checked={totals['glbs']}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
