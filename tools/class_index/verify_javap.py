"""Cross-check symbolic site counts with the JDK's independent disassembler."""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def main() -> None:
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=root.parent / "Project.Zomboid.v42.22.2/projectzomboid.jar")
    parser.add_argument("--graph", type=Path, default=root / "local/coverage/method-sites.json.gz")
    parser.add_argument("--javap", default=shutil.which("javap"))
    parser.add_argument("--output", type=Path, default=root / "docs/coverage/javap-crosscheck.json")
    args = parser.parse_args()
    if not args.javap: raise ValueError("javap must be available")
    with gzip.open(args.graph, "rt", encoding="utf-8") as source: graph = json.load(source)
    source_hash = hashlib.sha256(args.jar.read_bytes()).hexdigest()
    if source_hash != graph["sourceJarSha256"]: raise ValueError("Graph and JAR differ")
    owners = ["zombie/GameWindow", "zombie/GameTime", "zombie/core/random/RandAbstract", "zombie/inventory/ItemContainer", "zombie/characters/CharacterTimedActions/BaseAction", "zombie/characters/BodyDamage/Thermoregulator", "zombie/SoundManager", "zombie/iso/IsoChunk", "zombie/core/SpriteRenderer"]
    records = []
    for owner in owners:
        cls = next(value for value in graph["classes"] if value["name"] == owner)
        command = [args.javap, "-classpath", str(args.jar), "-p", "-c", "-constants", owner.replace("/", ".")]
        text = run_bounded(command, timeout_s=120, check=True, capture_output=True, text=True, encoding="utf-8", errors="replace").stdout
        counts = {
            "callSites": len(re.findall(r"^\s+\d+:\s+invoke(?:virtual|special|static|interface|dynamic)\b", text, re.M)),
            "fieldSites": len(re.findall(r"^\s+\d+:\s+(?:getstatic|putstatic|getfield|putfield)\b", text, re.M)),
            "typeSites": len(re.findall(r"^\s+\d+:\s+(?:new|anewarray|checkcast|instanceof|multianewarray)\b", text, re.M)),
        }
        expected = {"callSites": sum(len(m["calls"]) for m in cls["methods"]), "fieldSites": sum(len(m["fieldSites"]) for m in cls["methods"]), "typeSites": sum(len(m["typeSites"]) for m in cls["methods"])}
        if counts != expected: raise ValueError(f"javap differs for {owner}: {counts} != {expected}")
        records.append({"owner": owner, "counts": counts, "matches": True, "command": command})
    report = {"sourceJarSha256": source_hash, "scope": "Independent javap opcode-site counts for nine representative classes; no runtime equivalence claim", "status": "passed", "classes": records}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"status": "passed", "classes": len(records), "output": str(args.output)}))


if __name__ == "__main__": main()
