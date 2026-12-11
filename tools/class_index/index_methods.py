"""Index symbolic call/field sites in every game method without loading classes.

The output is a declared-target graph, not a resolved runtime/virtual call graph.
No acquired bytecode or code bodies are copied into tracked files.
"""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import gzip
import hashlib
import json
from pathlib import Path
import struct
import zipfile


class Reader:
    def __init__(self, data: bytes):
        self.data, self.position = data, 0

    def take(self, count: int) -> bytes:
        if count < 0 or self.position + count > len(self.data):
            raise ValueError("Truncated class structure")
        value = self.data[self.position:self.position + count]
        self.position += count
        return value

    def number(self, count: int) -> int:
        return int.from_bytes(self.take(count), "big")

    def u1(self) -> int: return self.number(1)
    def u2(self) -> int: return self.number(2)
    def u4(self) -> int: return self.number(4)


LENGTHS = {opcode: 1 for opcode in range(202)}
for opcode in [16, 18, *range(21, 26), *range(54, 59), 169, 188]:
    LENGTHS[opcode] = 2
for opcode in [17, 19, 20, 132, *range(153, 169), *range(178, 185), 187, 189, 192, 193, 198, 199]:
    LENGTHS[opcode] = 3
LENGTHS[197] = 4
for opcode in [185, 186, 200, 201]:
    LENGTHS[opcode] = 5
CALLS = {182: "invokevirtual", 183: "invokespecial", 184: "invokestatic", 185: "invokeinterface", 186: "invokedynamic"}
FIELDS = {178: "getstatic", 179: "putstatic", 180: "getfield", 181: "putfield"}
TYPES = {187: "new", 189: "anewarray", 192: "checkcast", 193: "instanceof", 197: "multianewarray"}


def instructions(code: bytes) -> tuple[list[tuple[int, int, int]], int]:
    """Decode all instruction extents and verify direct branch destinations."""
    index, decoded, branches = 0, [], []
    while index < len(code):
        opcode = code[index]
        if opcode not in LENGTHS:
            raise ValueError(f"Reserved opcode {opcode} at {index}")
        size = LENGTHS[opcode]
        if opcode in (170, 171):
            start = index + 1 + (-index - 1) % 4
            if start + 8 > len(code):
                raise ValueError("Truncated switch")
            default = struct.unpack_from(">i", code, start)[0]
            branches.append(index + default)
            if opcode == 170:
                if start + 12 > len(code):
                    raise ValueError("Truncated tableswitch")
                low, high = struct.unpack_from(">ii", code, start + 4)
                count = high - low + 1
                if count <= 0 or start + 12 + count * 4 > len(code):
                    raise ValueError("Invalid tableswitch extent")
                for offset in range(count):
                    branches.append(index + struct.unpack_from(">i", code, start + 12 + offset * 4)[0])
                size = start + 12 + count * 4 - index
            else:
                count = struct.unpack_from(">i", code, start + 4)[0]
                if count < 0 or start + 8 + count * 8 > len(code):
                    raise ValueError("Invalid lookupswitch extent")
                for offset in range(count):
                    branches.append(index + struct.unpack_from(">i", code, start + 12 + offset * 8)[0])
                size = start + 8 + count * 8 - index
        elif opcode == 196:
            if index + 1 >= len(code):
                raise ValueError("Truncated wide")
            if code[index + 1] == 132:
                size = 6
            elif code[index + 1] in [*range(21, 26), *range(54, 59), 169]:
                size = 4
            else:
                raise ValueError("Invalid wide opcode")
        if index + size > len(code):
            raise ValueError("Instruction extends past Code attribute")
        if 153 <= opcode <= 168 or opcode in (198, 199):
            branches.append(index + struct.unpack_from(">h", code, index + 1)[0])
        elif opcode in (200, 201):
            branches.append(index + struct.unpack_from(">i", code, index + 1)[0])
        decoded.append((index, opcode, size))
        index += size
    starts = {offset for offset, _, _ in decoded}
    if index != len(code) or any(target not in starts for target in branches):
        raise ValueError("Branch destination is not an instruction boundary")
    return decoded, len(branches)


def parse_class(data: bytes) -> dict:
    reader = Reader(data)
    if reader.u4() != 0xcafebabe:
        raise ValueError("Not a class file")
    minor, major = reader.u2(), reader.u2()
    pool: list = [None] * reader.u2()
    index = 1
    while index < len(pool):
        tag = reader.u1()
        if tag == 1:
            pool[index] = (tag, reader.take(reader.u2()).decode("utf-8", "replace"))
        elif tag in (3, 4): pool[index] = (tag, reader.take(4).hex())
        elif tag in (5, 6):
            pool[index] = (tag, reader.take(8).hex())
            index += 1
        elif tag in (7, 8, 16, 19, 20): pool[index] = (tag, reader.u2())
        elif tag in (9, 10, 11, 12, 17, 18): pool[index] = (tag, reader.u2(), reader.u2())
        elif tag == 15: pool[index] = (tag, reader.u1(), reader.u2())
        else: raise ValueError(f"Unknown constant pool tag {tag}")
        index += 1

    def text(index: int) -> str:
        if not pool[index] or pool[index][0] != 1:
            raise ValueError("Expected UTF8 constant")
        return pool[index][1]

    def class_name(index: int) -> str | None:
        return text(pool[index][1]) if index else None

    def member(index: int) -> dict:
        entry = pool[index]
        if entry[0] not in (9, 10, 11):
            raise ValueError("Expected field or method reference")
        name_type = pool[entry[2]]
        return {"owner": class_name(entry[1]), "name": text(name_type[1]), "descriptor": text(name_type[2])}

    def attrs(source: Reader) -> list:
        return [(text(source.u2()), source.take(source.u4())) for _ in range(source.u2())]

    flags, this, parent = reader.u2(), reader.u2(), reader.u2()
    interfaces = [class_name(reader.u2()) for _ in range(reader.u2())]
    fields = []
    for _ in range(reader.u2()):
        access, name, descriptor = reader.u2(), reader.u2(), reader.u2()
        attrs(reader)
        fields.append({"name": text(name), "descriptor": text(descriptor), "access": access})
    methods = []
    for _ in range(reader.u2()):
        access, name, descriptor = reader.u2(), reader.u2(), reader.u2()
        record = {"name": text(name), "descriptor": text(descriptor), "access": access, "native": bool(access & 0x100), "codeBytes": 0, "instructions": 0, "branches": 0, "calls": [], "fieldSites": [], "typeSites": []}
        for attr_name, payload in attrs(reader):
            if attr_name != "Code": continue
            code_reader = Reader(payload)
            code_reader.take(4)  # max_stack, max_locals
            code = code_reader.take(code_reader.u4())
            decoded, branches = instructions(code)
            record.update(codeBytes=len(code), codeSha256=hashlib.sha256(code).hexdigest(), instructions=len(decoded), branches=branches)
            for offset, opcode, _ in decoded:
                if opcode not in CALLS | FIELDS | TYPES: continue
                cp_index = struct.unpack_from(">H", code, offset + 1)[0]
                if opcode == 186:
                    dynamic = pool[cp_index]
                    if dynamic[0] != 18: raise ValueError("Bad invokedynamic constant")
                    name_type = pool[dynamic[2]]
                    record["calls"].append({"offset": offset, "opcode": CALLS[opcode], "name": text(name_type[1]), "descriptor": text(name_type[2]), "bootstrapIndex": dynamic[1]})
                elif opcode in CALLS:
                    if pool[cp_index][0] not in (10, 11): raise ValueError("Bad invoke target")
                    record["calls"].append({"offset": offset, "opcode": CALLS[opcode], **member(cp_index)})
                elif opcode in FIELDS:
                    if pool[cp_index][0] != 9: raise ValueError("Bad field target")
                    record["fieldSites"].append({"offset": offset, "opcode": FIELDS[opcode], **member(cp_index)})
                else:
                    record["typeSites"].append({"offset": offset, "opcode": TYPES[opcode], "type": class_name(cp_index)})
            starts = {offset for offset, _, _ in decoded}
            exceptions = []
            for _ in range(code_reader.u2()):
                begin, end, handler, kind = [code_reader.u2() for _ in range(4)]
                if begin not in starts or end not in starts | {len(code)} or handler not in starts:
                    raise ValueError("Exception handler outside instruction boundaries")
                exceptions.append({"start": begin, "end": end, "handler": handler, "catchType": class_name(kind)})
            record["exceptions"] = exceptions
            attrs(code_reader)
            if code_reader.position != len(payload): raise ValueError("Trailing Code bytes")
        methods.append(record)
    bootstrap = []
    for attr_name, payload in attrs(reader):
        if attr_name != "BootstrapMethods": continue
        bootstrap_reader = Reader(payload)
        for _ in range(bootstrap_reader.u2()):
            method, arguments = bootstrap_reader.u2(), [bootstrap_reader.u2() for _ in range(bootstrap_reader.u2())]
            handle = pool[method]
            if handle[0] != 15: raise ValueError("Bad bootstrap handle")
            bootstrap.append({"method": {"handleKind": handle[1], **member(handle[2])}, "argumentHandles": [{"handleKind": pool[arg][1], **member(pool[arg][2])} for arg in arguments if pool[arg][0] == 15]})
        if bootstrap_reader.position != len(payload): raise ValueError("Trailing bootstrap bytes")
    for method in methods:
        for call in method["calls"]:
            if "bootstrapIndex" in call:
                call["bootstrap"] = bootstrap[call["bootstrapIndex"]]
    if reader.position != len(data): raise ValueError("Trailing class bytes")
    return {"name": class_name(this), "parent": class_name(parent), "interfaces": interfaces, "flags": flags, "major": major, "minor": minor, "classSha256": hashlib.sha256(data).hexdigest(), "fields": fields, "methods": methods}


ROOTS = {
    "update": [("zombie/GameWindow", ["logic", "frameStep", "mainThreadStep"]), ("zombie/gameStates/IngameState", ["update", "updateInternal", "updateManagers"]), ("zombie/iso/IsoWorld", ["update", "updateInternal", "updateWorld", "updateThread"]), ("zombie/GameTime", ["update"])],
    "save_load": [("zombie/GameWindow", ["save", "WriteString", "ReadString"]), ("zombie/iso/IsoChunk", ["Save", "LoadFromBuffer", "LoadFromDisk", "LoadFromDiskOrBufferInternal", "LoadChunk"]), ("zombie/GameTime", ["save", "load"])],
    "render": [("zombie/GameWindow", ["render", "renderInternal"]), ("zombie/gameStates/IngameState", ["render", "renderInternal", "renderFrameInternal"]), ("zombie/core/opengl/RenderThread", ["renderLoop", "renderStep"]), ("zombie/core/SpriteRenderer", ["render", "renderQueued", "NewFrame"])],
    "audio": [("zombie/SoundManager", ["Update", "update1", "update2", "update3", "update4", "startEvent", "stopEvent", "updateEvent"])],
    "network": [("zombie/network/GameServer", ["main", "mainLoopDealWithNetData"]), ("zombie/network/GameClient", ["update", "mainLoopDealWithNetData", "mainLoopHandlePacketInternal"])],
    "scripts": [("zombie/Lua/LuaManager", ["init", "RunLua", "RunLuaInternal"]), ("zombie/Lua/LuaEventManager", ["triggerEvent", "RunQueuedEvents", "RunQueuedEventsInternal"])],
    "actions_transactions": [("zombie/characters/CharacterTimedActions/BaseAction", ["update", "finished", "start", "stop"]), ("zombie/characters/CharacterTimedActions/LuaTimedActionNew", ["valid", "start", "update", "stop", "perform", "complete"]), ("zombie/core/ActionManager", ["update"]), ("zombie/core/NetTimedAction", ["getDuration", "getAdjustedDuration", "perform"])],
    "inventory": [("zombie/inventory/ItemContainer", ["AddItem", "Remove", "getCapacity", "getEffectiveCapacity", "chainContainsContainingItem", "getCharacter"]), ("zombie/inventory/InventoryItem", ["Use"])],
    "survival": [("zombie/characters/Stats", ["get", "set", "add", "remove", "reset"]), ("zombie/characters/BodyDamage/Thermoregulator", ["update", "getTimedActionTimeModifier", "updateBodyMultipliers"])],
    "random_time": [("zombie/GameTime", ["getMultiplier", "getWorldAgeHours", "getTimeDeltaFromMultiplier"]), ("zombie/core/random/RandAbstract", ["Next"]), ("zombie/core/random/RandInterface", ["NextBool"]), ("zombie/iso/worldgen/WorldGenParams", ["getRandom", "setSeedString"])],
    "ai": [("zombie/ai/StateMachine", ["changeState", "update", "stateAnimEvent"])],
    "navigation": [("zombie/pathfind/PolygonalMap2", ["init", "squareChanged", "addRequest", "cancelRequest", "updateMain", "updateThread"])],
    "population": [("zombie/popman/ZombiePopulationManager", ["init", "registerZombie", "virtualizeZombie", "addChunkToWorld", "removeChunkFromWorld", "updateRealZombies", "updateMain", "updateThread"])],
    "physics": [("zombie/core/physics/WorldSimulation", ["create", "destroy", "update", "activateChunkMap", "deactivateChunkMap"])],
    "vehicles": [("zombie/vehicles/VehicleManager", ["serverUpdate", "clientUpdate", "vehiclePosUpdate", "clientUpdateVehiclePos"])],
    "crafting": [("zombie/entity/components/crafting/recipe/CraftRecipeManager", ["Init", "getCraftDataForPlayer", "isValidRecipeForCharacter"]), ("zombie/entity/components/crafting/recipe/HandcraftLogic", ["startCraftAction", "stopCraftAction", "performCurrentRecipe"])],
    "fluids": [("zombie/entity/components/fluids/FluidContainer", ["adjustAmount", "transferTo", "Transfer", "save", "load"]), ("zombie/entity/components/fluids/FluidContainerUpdateSystem", ["updateSimulation"])],
    "world_regions_basements": [("zombie/iso/areas/isoregion/IsoRegions", ["init", "update", "squareChanged"]), ("zombie/basements/Basements", ["parseBasementDefinitions", "parseBasementAccessDefinitions", "onNewChunkLoaded"])],
    "animals": [("zombie/characters/animals/AnimalManagerWorker", ["loadChunk", "unloadChunk", "save"]), ("zombie/characters/animals/behavior/BaseAnimalBehavior", ["update", "goAttack"])],
    "weather_erosion": [("zombie/iso/weather/ClimateManager", ["update", "updateEveryTenMins", "save", "load"]), ("zombie/erosion/ErosionMain", ["updateMapNow", "loadChunk"])],
    "world_objects_farming_host": [("zombie/globalObjects/SGlobalObjectSystem", ["update", "chunkLoaded", "receiveClientCommand", "load", "save"])],
    "assets_content": [("zombie/asset/AssetManager", ["load", "unload", "reload"]), ("zombie/scripting/ScriptManager", ["Load", "LoadFile", "loadScripts"]), ("zombie/ZomboidFileSystem", ["init"])],
    "animation": [("zombie/core/skinnedmodel/advancedanimation/AdvancedAnimator", ["update", "updateInternal", "init"])],
    "input_ui": [("zombie/input/GameKeyboard", ["update"]), ("zombie/input/Mouse", ["update"]), ("zombie/ui/UIManager", ["init", "update", "updateUIElements"])],
    "fire_hazards": [("zombie/iso/objects/IsoFireManager", ["StartFire", "Update", "AddBurningCharacter"])],
}


def package(owner: str) -> str:
    # JVM array owners occasionally appear at clone sites; normalize their
    # component owner for package dependencies rather than inventing '[Lzombie'.
    while owner.startswith("["):
        owner = owner[1:]
    if owner.startswith("L") and owner.endswith(";"):
        owner = owner[1:-1]
    if owner.startswith("zombie/"):
        return "/".join(owner.split("/")[:2]) if owner.count("/") > 1 else "zombie (root)"
    return owner.split("/")[0]


def summarize(classes: list[dict], source_hash: str) -> tuple[dict, list]:
    totals, packages, native, roots = Counter(), {}, [], defaultdict(list)
    boundary_candidates = defaultdict(list)
    for cls in classes:
        name = package(cls["name"])
        entry = packages.setdefault(name, {"classes": 0, "methods": 0, "nativeMethods": 0, "codeBytes": 0, "instructions": 0, "callSites": 0, "fieldSites": 0, "outgoingPackages": Counter()})
        entry["classes"] += 1
        totals["classes"] += 1
        for method in cls["methods"]:
            if method["name"] != "<clinit>":
                priority = {"update": 0, "init": 1, "load": 2, "save": 3,
                            "start": 4, "process": 5, "render": 6}.get(method["name"], 7)
                boundary_candidates[name].append((
                    not bool(method["access"] & 1), method["name"] == "<init>",
                    priority, cls["name"], method["name"], method["descriptor"],
                    method["access"], method["native"]))
            totals["methods"] += 1
            entry["methods"] += 1
            if method["native"]:
                native.append({"owner": cls["name"], "name": method["name"], "descriptor": method["descriptor"], "access": method["access"]})
                totals["nativeMethods"] += 1
                entry["nativeMethods"] += 1
            if method["codeBytes"]: totals["methodsWithCode"] += 1
            for key in ["codeBytes", "instructions", "branches"]:
                totals[key] += method[key]
                if key in entry: entry[key] += method[key]
            for source_key, count_key in [("calls", "callSites"), ("fieldSites", "fieldSites"), ("typeSites", "typeSites")]:
                totals[count_key] += len(method[source_key])
                if count_key in entry: entry[count_key] += len(method[source_key])
            for call in method["calls"]:
                target = call.get("owner")
                if target: entry["outgoingPackages"][package(target)] += 1
                else: totals["dynamicCallSites"] += 1
            for domain, selectors in ROOTS.items():
                if any(owner == cls["name"] and method["name"] in methods for owner, methods in selectors):
                    roots[domain].append({"owner": cls["name"], "method": method["name"], "descriptor": method["descriptor"], "codeBytes": method["codeBytes"], "callSites": len(method["calls"]), "fieldSites": len(method["fieldSites"]), "stage": "symbolic_sites_indexed_runtime_order_unverified"})
    for name, entry in packages.items():
        entry["outgoingPackages"] = dict(sorted(entry["outgoingPackages"].items()))
        entry["owner"] = "integration coordinator; assign bounded writer when implementing"
        entry["status"] = "structurally indexed; behavioral coverage not implied"
        entry["consumer"] = "R1 coverage map and future subsystem differential fixtures"
        entry["inspectionBoundaryCandidates"] = [
            {"owner": owner, "method": method, "descriptor": descriptor,
             "access": access, "native": is_native,
             "status": "declared inspection boundary; external entry/runtime reachability unverified"}
            for _, _, _, owner, method, descriptor, access, is_native in
            sorted(boundary_candidates[name])[:3]]
        if not entry["inspectionBoundaryCandidates"]:
            raise ValueError(f"Package lacks a declared inspection boundary: {name}")
        entry["entryDomains"] = [domain for domain, entries in roots.items()
                                 if any(package(item["owner"]) == name for item in entries)]
    expected = {"classes": 5125, "methods": 57918, "nativeMethods": 392, "codeBytes": 4133100}
    for key, count in expected.items():
        if totals[key] != count: raise ValueError(f"Reference count mismatch {key}: {totals[key]} != {count}")
    if set(roots) != set(ROOTS): raise ValueError("A required root domain is missing")
    for domain, selectors in ROOTS.items():
        for owner, names in selectors:
            for name in names:
                if not any(item["owner"] == owner and item["method"] == name for item in roots[domain]):
                    raise ValueError(f"Required root selector absent: {owner}.{name}")
    summary = {"schemaVersion": 1, "sourceJarSha256": source_hash, "scope": "Every zombie/ method; complete instruction extent validation, symbolic invocation/field/type sites; no runtime dispatch resolution or full behavioral coverage", "entryBoundaryPolicy": "Hand-selected subsystem roots and deterministic declared candidates for every package are inspection anchors, not an exhaustive or resolved runtime entry graph. Behavioral admission is specified separately in ADMITTED_METHOD_MATRIX.md.", "totals": dict(totals), "selfChecks": {"referenceCountsMatch": True, "allInstructionExtentsValid": True, "allDirectBranchesAndHandlersOnInstructionBoundaries": True, "allRootSelectorsPresent": True, "everyPackageHasInspectionBoundaries": True}, "packages": dict(sorted(packages.items())), "entryRoots": dict(roots)}
    return summary, native


def main() -> None:
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=root.parent / "Project.Zomboid.v42.22.2/projectzomboid.jar")
    parser.add_argument("--private-output", type=Path, default=root / "local/coverage")
    parser.add_argument("--summary", type=Path, default=root / "docs/coverage/structural-summary.json")
    args = parser.parse_args()
    source_hash = hashlib.sha256(args.jar.read_bytes()).hexdigest()
    expected_hash = "3c4a7c5f149d784758c6fb5f8fa85f3a21d572e38bc081400e89035f8120d287"
    if source_hash != expected_hash:
        raise ValueError("Reference changed: update the manifest and expected counts deliberately")
    classes = []
    with zipfile.ZipFile(args.jar) as jar:
        for entry in sorted(jar.namelist()):
            if entry.startswith("zombie/") and entry.endswith(".class"):
                try: classes.append(parse_class(jar.read(entry)))
                except Exception as error: raise ValueError(f"{entry}: {error}") from error
    summary, native = summarize(classes, source_hash)
    args.private_output.mkdir(parents=True, exist_ok=True)
    graph_file = args.private_output / "method-sites.json.gz"
    graph_bytes = json.dumps({"sourceJarSha256": source_hash, "classes": classes}, separators=(",", ":")).encode()
    with graph_file.open("wb") as output:
        with gzip.GzipFile(filename="", mode="wb", fileobj=output, mtime=0) as compressed:
            compressed.write(graph_bytes)
    native_file = args.private_output / "native-methods.json"
    native_file.write_text(json.dumps(native, indent=2), encoding="utf-8")
    summary["privateGraph"] = {"path": "local/coverage/method-sites.json.gz", "sha256": hashlib.sha256(graph_file.read_bytes()).hexdigest(), "bytes": graph_file.stat().st_size, "nativeInventory": "local/coverage/native-methods.json", "nativeInventorySha256": hashlib.sha256(native_file.read_bytes()).hexdigest()}
    args.summary.parent.mkdir(parents=True, exist_ok=True)
    args.summary.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"summary": str(args.summary), "graph": str(graph_file), **summary["totals"], "selfChecks": summary["selfChecks"]}))


if __name__ == "__main__": main()
