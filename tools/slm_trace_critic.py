"""Report 12 Phase P3 — Offline model-agnostic SLM trace critic (stdlib only).

Reads deduplicated structural-signature telemetry emitted by `tools/dedup_commonsense_traces.py`,
selects the top recurring violations and strong negative soft-clause signatures, and proposes
declarative candidate edits (`proposed_patch.json`) to `assets/rules/commonsense_v1.json`.

Defaults strictly to offline mode (`--mode heuristic` or loopback OpenAI-compatible endpoints such
as `llama.cpp` / Ollama at `http://127.0.0.1:8080/v1/chat/completions`). Never mutates the live
rule pack directly; pass outputs straight into `tools/shadow_gate_commonsense.py`.
"""
import argparse
import ipaddress
import json
import pathlib
import sys
import urllib.parse
import urllib.request

SYSTEM_PROMPT = (
    "You are an offline commonsense knowledge engineer auditing a life-simulation rule pack. "
    "Given deduplicated TraceTuple structural signatures, return STRICT JSON of the form "
    '{"proposals": [{"kind": "soft_clause"|"hard_axiom"|"note", "id": "...", '
    '"rationale": "...", "evidence_sigs": ["..."], "spec": {...}}]}. '
    "Use only existing Layer 0 traits and keep soft weight_ml inside [-8000, 8000]."
)


def is_loopback_url(url: str) -> bool:
    parsed = urllib.parse.urlparse(url)
    host = (parsed.hostname or "").strip().lower()
    if host == "localhost":
        return True
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def heuristic_proposals(audit: dict, pack: dict) -> list[dict]:
    """Deterministic zero-server critic generating high-signal proposals from ranked signatures."""
    existing_ids = {a["id"] for a in pack.get("hard_axioms", [])} | {
        c["id"] for c in pack.get("soft_clauses", [])
    }
    proposals: list[dict] = []
    seen_tags: set[str] = set()

    violations = audit.get("violation_signatures") or audit.get("top_violations") or []
    signatures = audit.get("top_signatures") or audit.get("lowest_soft_energy_signatures") or []

    for ax, count in sorted((audit.get("axiom_counts") or {}).items(), key=lambda kv: -kv[1]):
        if count <= 0:
            continue
        proposals.append({
            "kind": "note",
            "id": f"investigate_{ax}",
            "rationale": f"Hard axiom {ax} fired on {count} trace rows; inspect repair routing before relaxing.",
            "evidence_sigs": [
                s["sig"]
                for s in violations
                if ax in (s.get("violated_axioms") or [])
            ][:5],
            "spec": {"axiom_id": ax, "row_count": count},
        })

    for row in signatures:
        sig = row.get("sig", "")
        cnt = int(row.get("count", 0))
        weather = row.get("weather", "")
        temp = row.get("temp_bucket", "")
        room = row.get("room", "")
        garment = row.get("garment", "")
        action = row.get("action", "")
        if (
            room.startswith("exterior")
            and temp in ("cold", "freezing")
            and garment not in ("cold_weather",)
            and "cold_roam_advisory" not in seen_tags
            and cnt >= 5
        ):
            seen_tags.add("cold_roam_advisory")
            cid = "S11_freezing_exposed_extra_penalty"
            proposals.append({
                "kind": "soft_clause" if cid not in existing_ids else "note",
                "id": cid,
                "rationale": (
                    f"{cnt} exterior {temp} ({weather}) rows observed wearing uninsulated '{garment}' "
                    f"during '{action}'; add steeper sub-zero penalty below 0 C to prioritize outerwear/shelter."
                ),
                "evidence_sigs": [sig],
                "spec": {
                    "id": cid,
                    "when": {
                        "all": [
                            {"temp_below_c": 0},
                            {"not": {"space_has": "ENCLOSED_INDOOR"}},
                            {"not": {"garment_has": "INSULATED"}},
                        ]
                    },
                    "weight_ml": -1800,
                },
            })
        if (
            room == "indoor_workshop"
            and garment == "work_uniform"
            and "workshop_uniform_bonus" not in seen_tags
        ):
            seen_tags.add("workshop_uniform_bonus")
        if (
            weather in ("rain", "light_rain", "heavy_storm")
            and room == "exterior_bus_stop"
            and "OVERHEAD_SHELTER" not in (row.get("space_traits") or [])
            and "rain_wait_shelter" not in seen_tags
            and cnt >= 2
        ):
            seen_tags.add("rain_wait_shelter")
            cid = "S12_rain_sheltered_wait_bonus"
            proposals.append({
                "kind": "soft_clause" if cid not in existing_ids else "note",
                "id": cid,
                "rationale": f"{cnt} exposed rain wait rows at bus stops; gently reward standing under awning shelter.",
                "evidence_sigs": [sig],
                "spec": {
                    "id": cid,
                    "when": {
                        "all": [
                            {"action_is": "CommuteTravel"},
                            "weather_precipitating",
                            {"space_has": "OVERHEAD_SHELTER"},
                        ]
                    },
                    "weight_ml": 950,
                },
            })

    if not proposals and "S11_formal_venue_dress_match" not in existing_ids:
        proposals.append({
            "kind": "soft_clause",
            "id": "S11_formal_venue_dress_match",
            "rationale": (
                "Zero hard-axiom regressions in audit corpus; optional Report 12 §5.2 dress-match "
                "prior rewarding FORMAL_GRADE attire inside FORMAL_VENUE spaces."
            ),
            "evidence_sigs": [s.get("sig", "") for s in signatures[:3]],
            "spec": {
                "id": "S11_formal_venue_dress_match",
                "when": {
                    "all": [
                        {"space_has": "FORMAL_VENUE"},
                        {"garment_has": "FORMAL_GRADE"},
                    ]
                },
                "weight_ml": 1200,
            },
        })
    return proposals


def call_local_slm(endpoint: str, model: str, audit: dict, max_sigs: int, timeout_s: int) -> list[dict]:
    brief = {
        "total_rows": audit.get("total_rows", 0),
        "unique_signatures": audit.get("unique_signatures", 0),
        "axiom_counts": audit.get("axiom_counts", {}),
        "top_violations": (audit.get("violation_signatures") or audit.get("top_violations") or [])[:max_sigs],
        "top_signatures": (audit.get("top_signatures") or audit.get("lowest_soft_energy_signatures") or [])[:max_sigs],
    }
    payload = json.dumps({
        "model": model,
        "temperature": 0.1,
        "response_format": {"type": "json_object"},
        "messages": [
            {"role": "system", "content": SYSTEM_PROMPT},
            {"role": "user", "content": json.dumps(brief, ensure_ascii=True)},
        ],
    }).encode("utf-8")
    req = urllib.request.Request(
        endpoint,
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout_s) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    content = data["choices"][0]["message"]["content"]
    parsed = json.loads(content)
    return list(parsed.get("proposals", []))


def main() -> int:
    ap = argparse.ArgumentParser(description="Offline SLM trace critic for Report 12 Phase P3.")
    ap.add_argument("audit_json", type=pathlib.Path, help="Output JSON from dedup_commonsense_traces.py")
    ap.add_argument(
        "--pack",
        type=pathlib.Path,
        default=pathlib.Path("assets/rules/commonsense_v1.json"),
        help="Baseline rule pack JSON",
    )
    ap.add_argument("--out", type=pathlib.Path, required=True, help="Output proposed patch JSON")
    ap.add_argument("--mode", choices=("heuristic", "slm"), default="heuristic")
    ap.add_argument("--endpoint", default="http://127.0.0.1:8080/v1/chat/completions")
    ap.add_argument("--model", default="local-instruct")
    ap.add_argument("--max-sigs", type=int, default=25)
    ap.add_argument("--timeout", type=int, default=60)
    ap.add_argument("--allow-remote", action="store_true", help="Explicitly permit non-loopback endpoint URLs")
    args = ap.parse_args()

    audit = json.loads(args.audit_json.read_text(encoding="utf-8"))
    pack = json.loads(args.pack.read_text(encoding="utf-8"))

    if args.mode == "slm":
        if not args.allow_remote and not is_loopback_url(args.endpoint):
            print(f"ERROR: refusing non-loopback SLM endpoint without --allow-remote: {args.endpoint}", file=sys.stderr)
            return 2
        proposals = call_local_slm(args.endpoint, args.model, audit, args.max_sigs, args.timeout)
    else:
        proposals = heuristic_proposals(audit, pack)

    out_doc = {
        "schema_version": 1,
        "mode": args.mode,
        "source_audit": str(args.audit_json),
        "baseline_pack_id": pack.get("pack_id", "unknown"),
        "proposal_count": len(proposals),
        "proposals": proposals,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(out_doc, indent=2) + "\n", encoding="utf-8")
    print(f"CRITIC_OK mode={args.mode} proposals={len(proposals)} out={args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
