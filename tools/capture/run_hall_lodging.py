"""Film a native route through an installed hotel's public and private circulation.

Windows, Python 3.10+, Shapely 2, javac/jar, MSVC C++ and FFmpeg on PATH or installed for the
reference launcher. From the repository root, for example:

    uv run --with "shapely>=2,<3" python tools/capture/run_hall_lodging.py "D:/My Games/Zomboid" 27

Records 17, 21 and 27 run from street to upper bath, and 20 runs through the restaurant to the
service yard with listener measurements. All coordinates come from
the selected installation. A fresh private sandbox uses a research character, native walking
and timed door actions. The driver logs and clears a locked door when passage requires it.
The report, itinerary, native screenshots, movie and original FMOD WAV stay under local/reference.
Launch the game normally once first. If its settings live outside ~/Zomboid, pass
--settings "path/to/options.ini" so the fresh cache inherits your recorded terms choice.
"""

import argparse
import json
import os
import shutil
import sys
import time
import uuid
from contextlib import ExitStack
from pathlib import Path

CAPTURE = Path(__file__).resolve().parent
sys.path.insert(0, str(CAPTURE.parent))
from common.proc_guard import run_bounded


def itinerary(installation, map_name, record):
    from attached_home_routes import read_edges
    from hotel_stair_routes import audit, packed_squares, select_hotel
    from mixed_use_inventory import address_rooms
    from motel_access import room_ownership

    if record == 20:
        from hotel_ground_program import measure, service_tour

        _, _, ground = measure(installation, map_name, record)
        return service_tour(*ground)[0]
    route = audit(installation, map_name, record_number=record)["highest_reachable_suite_route"]
    if not route:
        raise ValueError(f"No reachable hall-side suite in record {record}")
    map_root = installation / "media/maps" / map_name
    address, building = select_hotel(map_root, record)
    owners, labels = address_rooms({address: building})
    _, indoor, _ = room_ownership(owners, labels)
    tiles, _ = read_edges(installation, map_root, packed_squares(owners))
    start, guest = tuple(route["start"]), tuple(route["guest_bay"])
    doors = sorted((a, b) for edge in tiles.door for a, b in (edge, edge[::-1]))
    exterior = next(b for a, b in doors if a == start and b not in indoor and b in tiles.supported)
    bath_from, bath_to = next(
        (a, b)
        for a, b in doors
        if indoor.get(a) == indoor[guest] and b in indoor and labels[indoor[b]] == "bathroom"
    )
    stages = []

    def add(name, point, opening=None, shot=False):
        stage = {
            "name": name,
            "at": point,
            "room": labels[indoor[point]] if point in indoor else "outdoor",
        }
        if opening:
            stage["open"] = opening
        if shot:
            stage["shot"] = f"{len(stages) + 1:02}-{name}"
        stages.append(stage)

    add("street-entrance", exterior, start, True)
    add("ground-hall", start, shot=True)
    top = route["level"]
    for index, link in enumerate(route["landings_and_gates"]):
        a, b = link["from"], link["to"]
        if link["kind"] == "flight":
            add(f"stair-base-{a[2]}", tuple(a))
            add(f"landing-{b[2]}", tuple(b), shot=b[2] in {1, top // 2, top})
        else:
            add(f"common-gate-{index}", tuple(a), b)
            add(f"after-gate-{index}", tuple(b))
    hall = tuple(route["last_threshold_hall"])
    if record in (17, 27):
        add("guest-closed-baseline", hall, guest, True)
        stages[-1]["close"] = True
    add("guest-entrance", hall, guest, True)
    if record in (17, 27):
        add("guest-reclosed", hall, guest, True)
        stages[-1]["close"] = True
        add("guest-reopened", hall, guest, True)
        for stage in stages[-4:]:
            stage["light"] = {"hall": hall, "guest": guest, "bath": bath_to}
    add("guest-room", guest, shot=True)
    add("bath-door", bath_from, bath_to)
    add("private-bath", bath_to, shot=True)
    return stages


def lua(value):
    if isinstance(value, dict):
        return "{" + ", ".join(k + "=" + lua(v) for k, v in value.items()) + "}"
    if isinstance(value, (list, tuple)):
        return "{" + ", ".join(map(lua, value)) + "}"
    return json.dumps(value, ensure_ascii=False)


def put(run, filename, body):
    # The game polls commands once per frame. Only expose complete commands.
    pending = run / "pending.tmp"
    pending.write_text(body, encoding="utf-8")
    pending.replace(run / "commands" / filename)


def setup(run, cache, map_name, stages, terms):
    x, y, z = stages[0]["at"]
    save_name = "HallStudy" + uuid.uuid4().hex
    (run / "commands").mkdir()
    (cache / "options.ini").write_text(
        "version=8\nwidth=1280\nheight=720\nfullScreen=false\nfocusloss=false\nframeRate=60\n"
        f"termsOfServiceVersion={terms}\n",
        encoding="ascii",
    )
    (run / "itinerary.json").write_text(json.dumps(stages, indent=2), encoding="utf-8")
    put(
        run,
        "001.menu.lua",
        f"""
getCore():setOptionPauseOnFocusloss(false)
MainScreen.instance:setDefaultSandboxVars()
local world = getWorld()
world:setGameMode(GameMode.SANDBOX)
world:setWorld({lua(save_name)})
world:setMap({lua(map_name)})
Events.OnInitWorld.Remove(CharacterCreationProfession.initWorld)
Events.OnInitWorld.Add(function()
    getWorld():setLuaPosX({x})
    getWorld():setLuaPosY({y})
    getWorld():setLuaPosZ({z})
    getWorld():setLuaPlayerDesc(SurvivorFactory.CreateSurvivor(SurvivorType.Neutral, false))
    getWorld():getLuaTraits():clear()
    SandboxVars.Zombies = 6
    SandboxVars.StartTime = 4
end)
createWorld({lua(save_name)})
GameWindow.doRenderEvent(false)
forceChangeState(LoadingQueueState.new())
""",
    )
    prepare_walk(run, set_noon=True)


def prepare_walk(run, *, set_noon=False):
    put(run, "002.enter", "continue loaded world")
    put(
        run,
        "003.ingame.lua",
        ("getGameTime():setTimeOfDay(12)\n" if set_noon else "") + """
local player = getPlayer()
player:setGodMod(true)
player:setInvincible(true)
setGameSpeed(1)
local ticks = 0
local function loaded()
    ticks = ticks + 1
    if ticks < 130 or not player:getCurrentSquare() then return end
    Events.OnTick.Remove(loaded)
    if ISCharacterInfoWindow and ISCharacterInfoWindow.instance then ISCharacterInfoWindow.instance:close() end
    if SurvivalGuide and SurvivalGuide.instance then SurvivalGuide.instance:setVisible(false) end
    if getPlayerInventory(0) then getPlayerInventory(0):setVisible(false) end
    if getPlayerLoot(0) then getPlayerLoot(0):setVisible(false) end
    print("HALL_STUDY READY")
end
Events.OnTick.Add(loaded)
""",
    )


def observe(run, handle, until, timeout):
    import _winapi as win

    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if until():
            return
        if win.WaitForSingleObject(handle, 0) == win.WAIT_OBJECT_0:
            raise RuntimeError(f"Game exited early; see {run / 'stdout.log'}")
        time.sleep(0.3)
    raise TimeoutError(f"Timed out after {timeout:g} seconds; see {run / 'stdout.log'}")


def capture(run, cache, project, installation, stages, seconds, *, door_snapshots=None, walk_script="mixed_hotel_walk.lua"):
    import _winapi as win

    shell = shutil.which("pwsh") or "powershell.exe"
    run_bounded(
        [
            shell,
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            CAPTURE / "run_reference.ps1",
            "-RunName",
            run.name,
            "-ProjectRoot",
            project,
            "-Installation",
            installation,
            "-CacheDirectory",
            cache,
            "-WithAudio",
            "-CaptureSeconds",
            str(seconds),
        ],
        timeout_s=max(300, seconds + 120),
        check=True,
    )
    pid = json.loads((run / "launch.json").read_text(encoding="utf-8-sig"))["pid"]
    handle = win.OpenProcess(win.SYNCHRONIZE | 0x0001, False, pid)  # SYNCHRONIZE | PROCESS_TERMINATE

    def shutdown():
        if win.WaitForSingleObject(handle, 0) == win.WAIT_OBJECT_0:
            return
        try:
            put(run, "008.lua", "getCore():quitToDesktop()")
        finally:
            if win.WaitForSingleObject(handle, 10000) == win.WAIT_TIMEOUT:
                win.TerminateProcess(handle, 1)
                if win.WaitForSingleObject(handle, 10000) != win.WAIT_OBJECT_0:
                    raise RuntimeError(f"Unable to stop launched game PID {pid}")

    def stop_capture():
        if win.WaitForSingleObject(handle, 0) == win.WAIT_TIMEOUT:
            put(run, "007.ingame.capture-stop", "finish native video and FMOD")
            observe(
                run,
                handle,
                lambda: (run / "video-final.json").is_file() and (run / "audio-final.json").is_file(),
                40,
            )

    with ExitStack() as cleanup:
        cleanup.callback(win.CloseHandle, handle)
        cleanup.callback(shutdown)
        with (run / "stdout.log").open(encoding="utf-8", errors="replace") as log:

            def seen(token):
                for line in log:
                    if "HOTEL29 FAIL" in line:
                        raise RuntimeError(line.strip())
                    if token in line:
                        return True
                return False

            observe(run, handle, lambda: seen("HALL_STUDY READY"), 240)

            def snapshot(label):
                if door_snapshots and label in door_snapshots:
                    filename = label + ".ingame.door-objects"
                    put(run, filename, door_snapshots[label])
                    observe(
                        run, handle, lambda: (run / (filename + ".jsonl")).is_file(), 20
                    )

            snapshot("before-walk")
            cleanup.callback(stop_capture)
            if any(stage.get("light") for stage in stages):
                put(run, "003.ingame.room-fade-settings", "read current renderer settings")
            if any(stage.get("observe") for stage in stages):
                put(run, "003.ingame.interior-sound", "sample active listener and surrounding walls")
            put(run, "004.ingame.audio-start", str(run / "native-mixer.wav"))
            put(run, "005.ingame.video-start", "native framebuffer")
            observe(
                run,
                handle,
                lambda: (run / "video-status.json").is_file() and (run / "audio-status.json").is_file(),
                35,
            )
            walk = (CAPTURE / walk_script).read_text(encoding="utf-8")
            put(
                run,
                "006.ingame.lua",
                f"HotelWalkRun={lua(run.name)}\nHotelWalkSampleStairs=true\n"
                f"HotelWalkStages={lua(stages)}\n{walk}",
            )
            observe(run, handle, lambda: seen("HOTEL29 COMPLETE"), seconds)
            snapshot("after-walk")


def finish(run, cache, stages, record):
    def read(name):
        return json.loads((run / name).read_text(encoding="utf-8-sig"))

    video, audio = read("video-final.json"), read("audio-final.json")
    if not video.get("written") or video.get("encoderExit") != 0 or not audio.get("nonzeroSamples"):
        raise RuntimeError("Native frames or FMOD samples missing; inspect capture status")
    log = (run / "stdout.log").read_text(encoding="utf-8", errors="replace")
    hits = [
        line.split("HOTEL29 HIT\t", 1)[1].split("\t")
        for line in log.splitlines()
        if "HOTEL29 HIT\t" in line
    ]
    if [(h[1], tuple(map(int, h[3:6]))) for h in hits] != [(s["name"], s["at"]) for s in stages]:
        raise RuntimeError("Native arrival log does not match the derived itinerary")
    shots = [cache / "Screenshots" / run.name / (s["shot"] + ".png") for s in stages if "shot" in s]
    if any(not path.is_file() for path in shots):
        raise RuntimeError("One or more native screenshots missing")
    advance = (video["startedAtMillis"] - read("audio-start.json")["wallClockMillis"]) / 1000
    # Trim the earlier stream according to the common start clock. Keep both originals.
    run_bounded(
        [
            "ffmpeg",
            "-v",
            "error",
            "-ss",
            str(max(0, -advance)),
            "-i",
            run / "native-gameplay.mp4",
            "-ss",
            str(max(0, advance)),
            "-i",
            run / "native-mixer.wav",
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-ac",
            "2",
            "-b:a",
            "160k",
            "-shortest",
            "-movflags",
            "+faststart",
            run / "walk.mp4",
        ],
        timeout_s=300,
        check=True,
    )
    report = {
        "record": record,
        "waypoints": len(hits),
        "levels": sorted({int(h[5]) for h in hits}),
        "doors_opened_or_inspected": log.count("HOTEL29 DOOR\tbefore\t"),
        "research_unlocks": log.count("HOTEL29 RESEARCH_UNLOCK\t"),
        "screenshots": list(map(str, shots)),
        "native_frames": video["written"],
        "nonzero_pcm_samples": audio["nonzeroSamples"],
        "audio_precedes_video_seconds": advance,
        "movie": str(run / "walk.mp4"),
    }
    if any(stage["name"] == "guest-closed-baseline" for stage in stages):
        from hall_visibility import summarize

        measured = summarize(log)
        measured["renderer"] = read("room-fade-settings.json")
        (run / "room-visibility.json").write_text(json.dumps(measured, indent=2), encoding="utf-8")
        report["light_samples"] = measured["sample_count"]
    (run / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("installation", type=Path, help="Directory containing projectzomboid.jar")
    parser.add_argument("record", type=int, choices=(17, 20, 21, 27))
    parser.add_argument("--map", default="Muldraugh, KY", help="Installed map folder name")
    parser.add_argument(
        "--settings",
        type=Path,
        default=Path.home() / "Zomboid/options.ini",
        help="Existing game settings with the owner's recorded terms choice",
    )
    parser.add_argument(
        "--project-root",
        type=Path,
        default=CAPTURE.parent.parent,
        help="Repository containing the ignored local/ output directory",
    )
    args = parser.parse_args()
    installation = args.installation.resolve()
    if os.name != "nt" or not (installation / "jre64/bin/java.exe").is_file():
        parser.error("requires Windows and an installed distribution with jre64/bin/java.exe")
    if Path(args.map).name != args.map or args.map in (".", ".."):
        parser.error("--map must be a map folder name")
    if not args.settings.is_file():
        parser.error("launch the game once, or supply the existing options.ini with --settings")
    options = dict(
        line.split("=", 1)
        for line in args.settings.read_text(encoding="utf-8-sig").splitlines()
        if "=" in line
    )
    terms = options.get("termsOfServiceVersion", "")
    if not terms.isdecimal() or int(terms) < 1:
        parser.error("settings contain no recorded terms acceptance; complete first launch in the game")
    project = args.project_root.resolve()
    name = f"hall-{args.record}-{time.strftime('%Y%m%d-%H%M%S')}-{uuid.uuid4().hex[:8]}"
    run = project / "local/reference/runs" / name
    cache = project / "local/reference/hall caches" / name
    run.mkdir(parents=True)
    cache.mkdir(parents=True)
    print(f"Deriving native itinerary for record {args.record}. Evidence: {run}", flush=True)
    stages = itinerary(installation, args.map, args.record)
    setup(run, cache, args.map, stages, terms)
    capture(run, cache, project, installation, stages, max(180, 12 * len(stages)))
    finish(run, cache, stages, args.record)


if __name__ == "__main__":
    main()
