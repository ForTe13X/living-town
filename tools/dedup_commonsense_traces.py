"""Structural-signature deduplicator and violation ranker for Report 12 P0 JSONL traces.

Usage:
    python tools/dedup_commonsense_traces.py --out audit.json path/or/dir ...
"""
import argparse
import collections
import glob
import json
import pathlib
import sys


def iter_jsonl_files(inputs: list[str]) -> list[pathlib.Path]:
    files: list[pathlib.Path] = []
    for raw in inputs:
        p = pathlib.Path(raw)
        if p.is_dir():
            files.extend(sorted(p.rglob("*commonsense*.jsonl")))
        elif p.is_file():
            files.append(p)
        else:
            files.extend(pathlib.Path(m) for m in sorted(glob.glob(raw, recursive=True)))
    seen: set[pathlib.Path] = set()
    uniq = []
    for f in files:
        rf = f.resolve()
        if rf not in seen and f.is_file():
            seen.add(rf)
            uniq.append(f)
    return uniq


def main() -> int:
    ap = argparse.ArgumentParser(description="Deduplicate Report 12 P0 commonsense trace tuples.")
    ap.add_argument("inputs", nargs="+", help="JSONL files, directories, or glob patterns.")
    ap.add_argument("--out", type=pathlib.Path, required=True, help="Output summary JSON path.")
    ap.add_argument("--md", type=pathlib.Path, default=None, help="Optional Markdown report table.")
    ap.add_argument("--top", type=int, default=30, help="Top N unique signatures to emit.")
    args = ap.parse_args()

    files = iter_jsonl_files(args.inputs)
    total_rows = 0
    player_rows = 0
    npc_rows = 0
    axiom_counts: collections.Counter[str] = collections.Counter()
    clause_counts: collections.Counter[str] = collections.Counter()
    by_sig: dict[str, dict] = {}
    pack_hashes: set[str] = set()

    for fp in files:
        with fp.open("r", encoding="utf-8", errors="replace") as fh:
            for line in fh:
                line = line.strip()
                if not line:
                    continue
                rec = json.loads(line)
                total_rows += 1
                if rec.get("actor_kind") == "player":
                    player_rows += 1
                else:
                    npc_rows += 1
                if ph := rec.get("pack_hash"):
                    pack_hashes.add(ph)
                for ax in rec.get("violated_axioms", []):
                    axiom_counts[ax] += 1
                for cl, _ in rec.get("top_clauses", []):
                    clause_counts[cl] += 1
                sig = rec["sig"]
                entry = by_sig.get(sig)
                if entry is None:
                    entry = {
                        "sig": sig,
                        "count": 0,
                        "actor_kind": rec.get("actor_kind"),
                        "hour": rec.get("hour"),
                        "weather": rec.get("weather"),
                        "temp_bucket": rec.get("temp_bucket"),
                        "room": rec.get("room"),
                        "action": rec.get("action"),
                        "media": rec.get("media"),
                        "garment": rec.get("garment"),
                        "posture": rec.get("posture"),
                        "space_traits": rec.get("space_traits", []),
                        "object_traits": rec.get("object_traits", []),
                        "violated_axioms": rec.get("violated_axioms", []),
                        "soft_energy_ml": rec.get("soft_energy_ml", 0),
                        "top_clauses": rec.get("top_clauses", []),
                        "sample_ref": rec.get("sample_ref"),
                    }
                    by_sig[sig] = entry
                entry["count"] += 1

    unique_sigs = len(by_sig)
    ratio = round(total_rows / unique_sigs, 2) if unique_sigs else 0.0
    viol_sigs = sorted(
        (e for e in by_sig.values() if e["violated_axioms"]),
        key=lambda e: (-e["count"], e["sig"]),
    )
    neg_soft_sigs = sorted(
        (e for e in by_sig.values() if not e["violated_axioms"] and e["soft_energy_ml"] <= -2000),
        key=lambda e: (e["soft_energy_ml"], -e["count"], e["sig"]),
    )
    top_sigs = sorted(by_sig.values(), key=lambda e: (-e["count"], e["sig"]))[: args.top]

    summary = {
        "files_read": len(files),
        "pack_hashes": sorted(pack_hashes),
        "total_rows": total_rows,
        "player_rows": player_rows,
        "npc_rows": npc_rows,
        "unique_signatures": unique_sigs,
        "compression_ratio": ratio,
        "total_violation_rows": sum(e["count"] for e in viol_sigs),
        "unique_violation_signatures": len(viol_sigs),
        "axiom_counts": dict(axiom_counts.most_common()),
        "clause_counts": dict(clause_counts.most_common()),
        "violation_signatures": viol_sigs[: args.top],
        "lowest_soft_energy_signatures": neg_soft_sigs[: args.top],
        "top_frequency_signatures": top_sigs,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(summary, indent=2), encoding="utf-8")

    if args.md is not None:
        lines = [
            "# Commonsense P0 Shadow Audit Summary",
            "",
            f"- **Files:** `{len(files)}` | **Pack hash:** `{', '.join(sorted(pack_hashes)) or 'none'}`",
            f"- **Rows:** `{total_rows:,}` (`player={player_rows:,}`, `npc={npc_rows:,}`) -> **`{unique_sigs:,}` unique structural signatures** (`{ratio}x` compression)",
            f"- **Hard-axiom hits (`AuditOnly`):** `{summary['total_violation_rows']:,}` rows across `{len(viol_sigs)}` unique signatures",
            "",
            "## Ranked Hard-Axiom Counts",
            "",
            "| Axiom ID | Row Hits |",
            "|---|---:|",
        ]
        if axiom_counts:
            for ax, cnt in axiom_counts.most_common():
                lines.append(f"| `{ax}` | `{cnt:,}` |")
        else:
            lines.append("| *(none)* | `0` |")
        lines.extend([
            "",
            "## Top Violation Signatures",
            "",
            "| Sig | Count | Actor | Hour | Weather | Room | Action | Media | Garment | Violated Axioms |",
            "|---|---:|---|---:|---|---|---|---|---|---|",
        ])
        for e in viol_sigs[:20]:
            lines.append(
                f"| `{e['sig']}` | `{e['count']}` | `{e['actor_kind']}` | `{e['hour']:02d}` | `{e['weather']}` | `{e['room']}` | `{e['action']}` | `{e['media']}` | `{e['garment']}` | `{', '.join(e['violated_axioms'])}` |"
            )
        lines.extend([
            "",
            "## Top Soft-Clause Penalties (<= -2000 mlogit, No Hard Violation)",
            "",
            "| Sig | Count | Actor | Hour | Weather | Room | Action | Garment | Energy (mL) | Top Clause |",
            "|---|---:|---|---:|---|---|---|---|---:|---|",
        ])
        for e in neg_soft_sigs[:15]:
            tc = f"{e['top_clauses'][0][0]} ({e['top_clauses'][0][1]:+d})" if e["top_clauses"] else "-"
            lines.append(
                f"| `{e['sig']}` | `{e['count']}` | `{e['actor_kind']}` | `{e['hour']:02d}` | `{e['weather']}` | `{e['room']}` | `{e['action']}` | `{e['garment']}` | `{e['soft_energy_ml']}` | `{tc}` |"
            )
        args.md.parent.mkdir(parents=True, exist_ok=True)
        args.md.write_text("\n".join(lines) + "\n", encoding="utf-8")

    print(
        f"DEDUP_OK files={len(files)} rows={total_rows} unique={unique_sigs} "
        f"ratio={ratio}x viol_rows={summary['total_violation_rows']} viol_sigs={len(viol_sigs)}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
