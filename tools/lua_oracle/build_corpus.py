"""Execute literal installed Lua functions in the installed Kahlua VM.

Only explicitly declared host services are stubbed. Acquired function bodies and
class files remain in ignored local/. No game installation file is changed.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import random
import re
import struct
import sys

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def f(value: float) -> str: return struct.pack(">f", value).hex()
def d(value: float) -> str: return struct.pack(">d", value).hex()
def sha(data: bytes) -> str: return hashlib.sha256(data).hexdigest()


def vectors() -> list[dict]:
    output, rng = [], random.Random(20261115)
    def add(family: str, value: dict) -> None:
        output.append({"family": family, "case": f"{family}-{len(output):04d}", "input": value})
    for maximum in [-1, 0, 1, 1.00000001, 60, 120, float("inf"), float("nan")]:
        for unhappy in range(5):
            for drunk in range(5):
                for ignored in [False, True]:
                    add("pain_duration", {"max_time": d(maximum), "unhappy": unhappy, "drunk": drunk, "pains": [f(rng.choice([0, 10, 25, 100])) for _ in range(4)], "ignore_hands": ignored, "temp_modifier": f(rng.choice([0.5, 1, 1.3, 2]))})
    for uses in [-1, 0, 1, 3, 3.999999, 4, 5, 10, float("nan"), float("inf")]:
        for instant in [False, True]:
            add("drink_duration", {"uses": d(uses), "instant": instant})
    # Explicit reference anomaly and short-circuit cases precede randomized hosts.
    for alias in [False, True]:
        for poison in [0, 19, 20, 25]:
            for server in [False, True]:
                add("drink", {"uses": d(3), "percentage": d(1), "thirst": f(0.5), "poison": f(poison), "sickness": f(0.1), "fluid": f(1), "owned": True, "tainted": True, "iron_gut": False, "weak_stomach": False, "server": server, "stats_has_sickness": alias})
    for _ in range(500):
        add("drink", {"uses": d(rng.choice([0, 1, 2, 3, 4, 8])), "percentage": d(rng.choice([-1, 0, 0.25, 0.9499, 0.95, 0.950001, 1, 1.5])), "thirst": f(rng.choice([0, 0.05, 0.1, 0.2, 0.3, 1])), "poison": f(rng.choice([0, 5, 19, 20, 25])), "sickness": f(rng.choice([0, 0.2999, 0.3, 0.5])), "fluid": f(rng.choice([0, 0.05, 0.12, 0.24, 1, 5])), "owned": rng.choice([False, True]), "tainted": rng.choice([False, True]), "iron_gut": rng.choice([False, True]), "weak_stomach": rng.choice([False, True]), "server": rng.choice([False, True]), "stats_has_sickness": rng.choice([False, True])})
    return output


def transport(vector: dict) -> str:
    family, p = vector["family"], vector["input"]
    if family == "pain_duration":
        values = [p["max_time"], p["unhappy"], p["drunk"], p["ignore_hands"], p["temp_modifier"], ",".join(p["pains"])]
    elif family == "drink_duration": values = [p["uses"], p["instant"]]
    else: values = [p[name] for name in ["uses", "percentage", "thirst", "poison", "sickness", "fluid", "owned", "tainted", "iron_gut", "weak_stomach", "server", "stats_has_sickness"]]
    return "\t".join([family] + [str(value).lower() if isinstance(value, bool) else str(value) for value in values])


def extract(source: str, owner: str, name: str) -> str:
    match = re.search(r"^function " + re.escape(owner + ":" + name) + r"\(", source, re.M)
    if not match: raise ValueError(f"Missing installed Lua method {owner}:{name}")
    following = re.search(r"^function ", source[match.end():], re.M)
    end = match.end() + following.start() if following else len(source)
    return source[match.start():end]


def main() -> None:
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=root.parent / "Project.Zomboid.v42.22.2")
    parser.add_argument("--output", type=Path, default=root / "local/lua_oracle")
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 2: raise ValueError("At least two Java repeat runs required")
    args.output.mkdir(parents=True, exist_ok=True)
    jar = args.source / "projectzomboid.jar"
    jar_hash = sha(jar.read_bytes())
    if jar_hash != "3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287": raise ValueError("Reference JAR changed")
    classes, sources = args.output / "classes", args.output / "src"
    classes.mkdir(exist_ok=True); (sources / "zombie/core").mkdir(parents=True, exist_ok=True)
    core_stub = "package zombie.core; public class Core { public static boolean debug=false; }"
    (sources / "zombie/core/Core.java").write_text(core_stub, encoding="utf-8")
    java_source = Path(__file__).with_name("LuaOracle.java")
    run_bounded(["javac", "-encoding", "UTF-8", "-d", str(classes), str(sources / "zombie/core/Core.java"), str(java_source)], timeout_s=120, check=True)
    function_specs = [("ISBaseTimedAction", "adjustMaxTime", "ISBaseTimedAction.lua"), ("ISDrinkFromBottle", "drink", "ISDrinkFromBottle.lua"), ("ISDrinkFromBottle", "getDuration", "ISDrinkFromBottle.lua")]
    selected, provenance = [], []
    for owner, method, filename in function_specs:
        path = args.source / "media/lua/shared/TimedActions" / filename
        raw = path.read_bytes(); source = raw.decode("utf-8")
        block = extract(source, owner, method)
        selected.append(block)
        provenance.append({"source": str(path.relative_to(args.source)).replace("\\", "/"), "sourceSha256": sha(raw), "function": owner + ":" + method, "functionSliceSha256": sha(block.encode("utf-8")), "firstLine": source[:source.index(block)].count("\n") + 1, "lines": block.count("\n")})
    host_file = Path(__file__).with_name("host.lua")
    combined = "ISBaseTimedAction = {}\nISDrinkFromBottle = {}\n" + "\n".join(selected) + "\n" + host_file.read_text(encoding="utf-8")
    script = args.output / "literal-functions-with-host.lua"
    script.write_bytes(combined.encode("utf-8"))
    corpus = vectors()
    input_text = "\n".join(map(transport, corpus)) + "\n"
    command = [str(args.source / "jre64/bin/java.exe"), "-Djava.awt.headless=true", "-cp", str(classes), "LuaOracle", str(jar), str(classes), str(script)]
    outputs = []
    for run in range(args.runs):
        completed = run_bounded(command, timeout_s=240, input=input_text, text=True, encoding="utf-8", capture_output=True, cwd=args.source)
        (args.output / f"run-{run}.stdout").write_text(completed.stdout, encoding="utf-8")
        (args.output / f"run-{run}.stderr").write_text(completed.stderr, encoding="utf-8")
        if completed.returncode: raise RuntimeError(f"Lua oracle setup/execution failed; see {args.output}/run-{run}.stderr")
        lines = completed.stdout.splitlines()
        if len(lines) != len(corpus): raise ValueError(f"Oracle transport returned {len(lines)} lines for {len(corpus)} vectors")
        outputs.append([json.loads(line) for line in lines])
    differences = sum(value != outputs[0][index] for run in outputs[1:] for index, value in enumerate(run))
    if differences: raise ValueError(f"Java-to-Java Lua repeatability has {differences} differences")
    for vector, expected in zip(corpus, outputs[0]):
        raw_error = expected.pop("raw_error", None)
        vector["expected"] = expected
        if raw_error: vector["observation"] = {"rawLuaError": raw_error, "qualification": "Missing legacy getSickness host method is retained, not repaired"}
    corpus_path = args.output / "lua-vectors.jsonl"
    corpus_path.write_text("".join(json.dumps(v, separators=(",", ":")) + "\n" for v in corpus), encoding="utf-8")
    manifest = {"schemaVersion": 1, "referenceJarSha256": jar_hash, "stdlibLuaSha256": sha((args.source / "stdlib.lua").read_bytes()), "vm": "Installed se.krka.kahlua VM/compiler and J2SE platform from exact reference JAR", "functions": provenance, "hostSha256": sha(host_file.read_bytes()), "javaTransportSha256": sha(java_source.read_bytes()), "coreStub": core_stub, "loader": "Isolated byte-array class loader; original VM bytes and explicitly unsigned Core.debug stub, resource loading from original JAR", "threadOwner": "KahluaThread.debugOwnerThread explicitly bound to current Java transport thread for pcall", "hostBoundaries": ["Four hand/forearm pain nodes, mood integers and body temperature modifier injected", "Character stats float getter/mutation boundaries injected with [0,1] thirst and [0,100] poison clamping", "Fluid amount float read/write, inventory ownership, traits, server flag and sync/damage callbacks injected", "stats_has_sickness=false preserves missing getSickness; true is explicitly controlled alias fixture, not original-game fix"], "runs": args.runs, "javaToJavaDifferences": differences, "vectors": len(corpus), "byFamily": {family: sum(v["family"] == family for v in corpus) for family in sorted({v["family"] for v in corpus})}, "corpusSha256": sha(corpus_path.read_bytes()), "command": command, "workingDirectory": str(args.source), "candidateParityTested": False}
    (args.output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"corpus": str(corpus_path), **{key: manifest[key] for key in ["vectors", "byFamily", "runs", "javaToJavaDifferences", "corpusSha256"]}}))


if __name__ == "__main__": main()
