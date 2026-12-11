"""Count selected shipped recipes and verify the compiled crafting data flow using javap."""

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from common.proc_guard import run_bounded

LOGIC = "zombie.entity.components.crafting.CraftLogic"
DATA = "zombie.entity.components.crafting.recipe.CraftRecipeData"
FAMILIES = ["carpentry", "cooking", "farming", "jarring", "tailoring", "tailoring_knitting"]


def bytecode_edges(jar, java, class_name, pairs):
    result = run_bounded(
        [java, "-p", "-c", "-classpath", str(jar), class_name],
        capture_output=True, check=True, text=True,
    )
    methods = {}
    current = None
    for line in result.stdout.splitlines():
        declaration = re.match(r"^  [^ ]+.*?([\w$]+)\([^)]*\).*;$", line)
        if declaration:
            current = declaration[1]
            methods.setdefault(current, set())
            continue
        call = re.search(r"// (?:InterfaceMethod|Method) (?:[\w/$]+\.)?([\w$]+):", line)
        if current and call:
            methods[current].add(call[1])
    return {source + " -> " + target: target in methods.get(source, ())
            for source, target in pairs}


def profile(root, java):
    jar = root / "projectzomboid.jar"
    files = root / "media" / "scripts" / "generated" / "recipes"
    recipes = {}
    for family in FAMILIES:
        data = (files / f"recipes_{family}.txt").read_text(encoding="utf-8-sig")
        text = re.sub(r"(?m)//[^\n]*|/\*.*?\*/", "", data, flags=re.S)
        blocks = re.split(r"(?m)^\s*craftRecipe\s+\w+", text)[1:]
        recipes[family] = {
            "recipes": len(blocks),
            "withInputs": sum(bool(re.search(r"\binputs\s*\{", b)) for b in blocks),
            "withOutputs": sum(bool(re.search(r"\boutputs\s*\{", b)) for b in blocks),
            "withDuration": sum(bool(re.search(r"(?mi)^\s*time\s*=", b)) for b in blocks),
        }
    edges = {
        LOGIC: bytecode_edges(jar, java, LOGIC, [
            ("canStartWithInventoryItems", "willInputsAccommodate"),
            ("canStartWithInventoryItems", "willOutputsAccommodate"),
            ("willOutputsAccommodate", "getFreeOutputSlotCount"),
            ("onStart", "createRecipeOutputs"),
            ("save", "saveInProgessCraftData"),
            ("load", "loadInProgressCraftData"),
        ]),
        DATA: bytecode_edges(jar, java, DATA, [
            ("consumeInputs", "consumeInputsInternal"), ("createOutputs", "createOutputsInternal"),
            ("save", "saveInputs"), ("load", "loadInputs"),
        ]),
    }
    action = root / "media/lua/shared/Farming/TimedActions/ISHarvestPlantAction.lua"
    lua = action.read_text(encoding="utf-8-sig")
    with jar.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"jarSha256": digest,
            "recipes": recipes, "callsObserved": edges,
            "harvestAction": {"methods": re.findall(r"^function\s+\w+:(\w+)\(", lua, re.M),
                              "delegatesToFarmSystem": bool(re.search(r"SFarmingSystem\.instance:harvest\(", lua))}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("install", type=Path)
    parser.add_argument("--javap", default="javap")
    args = parser.parse_args()
    print(json.dumps(profile(args.install, args.javap), indent=2))
