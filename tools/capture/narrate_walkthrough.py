"""Synthesize an authored English cast, aligned captions and an eight-minute bed.

Only authored commentary is submitted to the public Edge TTS service. Captures,
logs, paths, game assets and private identifiers are never sent to it. The local
log selects factual wording and records unresolved chapter outcomes.
"""
from __future__ import annotations

import argparse
import asyncio
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys

import edge_tts

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


TIMES = [0, 30, 65, 100, 135, 175, 215, 260, 310, 365, 410, 450]
TITLES = ["A controlled beginning", "Approaching the kitchen", "One item, one owner", "Thirst has a cost", "A short meal", "Opening the route", "Outside the shelter", "A controlled threat", "Retreat and recovery", "Inspect the consequence", "Preserve this world", "The research checkpoint"]


def observe(run_root: Path) -> dict:
    log_path = run_root / "stdout.log"
    raw = log_path.read_bytes()
    text = raw.decode("utf-8", "replace")
    stages = {int(value) for value in re.findall(r"REFERENCE_CAPTURE chapter\s+(\d+)", text)}
    errors = sorted({int(value) for value in re.findall(r"REFERENCE_CAPTURE action_error\s+(\d+)", text)})
    traces = []
    for match in re.finditer(r"REFERENCE_TRACE\s+([\d.]+)\s+([^\r\n]+)", text):
        try:
            values = [float(value) for value in match[2].split()]
            if len(values) >= 6:
                traces.append({"time": float(match[1]), "x": values[0], "y": values[1], "thirst": values[4], "items": int(values[5])})
        except ValueError:
            continue
    first, last = (traces[0], traces[-1]) if traces else ({}, {})
    def stage_traces(index: int) -> list:
        return [value for value in traces if TIMES[index] <= value["time"] < (TIMES[index+1] if index < 11 else 481)]
    moved = {}
    for index in range(12):
        segment = stage_traces(index)
        moved[str(index)] = bool(segment and max(abs(value["x"]-segment[0]["x"]) + abs(value["y"]-segment[0]["y"]) for value in segment) > 0.25)
    drinking = stage_traces(3)
    thirst_drop = bool(drinking and max(value["thirst"] for value in drinking) - min(value["thirst"] for value in drinking) > 0.05)
    inspection = re.search(r"REFERENCE_CAPTURE inspect\s+(\S+)\s+(\S+)", text)
    inspection_health = float(inspection[2]) if inspection else None
    started = re.search(r"REFERENCE_CAPTURE started\s+(\d+)", text)
    return {"logSha256": hashlib.sha256(raw).hexdigest(), "logBytes": len(raw), "controllerStartedAtMillis": int(started[1]) if started else None, "stagesSeen": sorted(stages), "actionErrorStages": errors, "finished": bool(re.search(r"REFERENCE_CAPTURE finished", text)), "lastTraceSeconds": last.get("time", 0), "firstState": first, "lastState": last, "movementObservedByStage": moved, "drinkThirstDropObserved": thirst_drop, "healthAtInspection": inspection_health}


def commentary(facts: dict) -> list[str]:
    errors, seen = set(facts["actionErrorStages"]), set(facts["stagesSeen"])
    def outcome(stage: int, observed: str, pending: str) -> str:
        if stage in errors:
            return "There is a logged error in this chapter, so I am treating the requested action as an attempt, not declaring the whole step successful. "
        return observed if stage in seen else pending
    return [
        "All right, we are beginning inside the original game. This is Project Zomboid running its own Java engine: the house, character, lighting and sound belong to that reference. Our controller supplies timed inputs in a tutorial scenario. That setup does not guarantee survival. This is a controlled observation, rather than an ordinary challenge. The Bevy implementation is separate and currently covers selected rules. Today we are watching the reference those rules must eventually agree with, while keeping its consequences and rough edges visible.",
        ("The movement trace confirms that our character changed position during the approach. " if facts["movementObservedByStage"]["1"] else "The next request is a short approach toward the kitchen; completion still needs observation. ") + "Watch the feet settle against the world grid, then follow what the camera chooses to reveal around the character. A destination request is only the beginning: pathfinding, collision, turning and animation still have to cooperate. For the Rust work, this is why we preserve an input trace and inspect the resulting state. A character reaching roughly the right place would be a useful demonstration, but it would not yet establish matching movement.",
        outcome(2, "The controller has reached the inventory chapter and requested real timed transfers. ", "Now we are setting up the inventory chapter with real timed transfer requests. ") + "One item should have one owner, and moving it can trigger more than a list change. There are callbacks, processing registrations and save flags behind that small gesture. We have already found that the original low-level insertion method does not itself enforce every capacity rule. That detail matters: replacing it with a cleaner universal rule could change behavior. Watch the actual inventory and progress feedback, rather than assuming a queued request has already committed.",
        outcome(3, "We are at the drinking chapter. ", "The drinking chapter asks the character to use the bottle. ") + ("The recorded thirst values drop within this chapter, giving us a concrete state change to inspect. " if facts["drinkThirstDropObserved"] else "We need the progress and recorded thirst values before calling the drink complete. ") + "The interesting part is the connection between action time, item ownership and survival state. Our isolated tests execute the literal installed drinking function in its real Lua virtual machine, with declared host services. They even preserve an old missing-method failure on one tainted-water path. We do not silently repair that and then claim we matched the reference.",
        outcome(4, "The meal request is now part of the sequence. ", "Next comes a short meal request. ") + "Keep an eye on when the animation begins, when progress advances and when the item changes. Those moments are not automatically the same event. In the compiled engine, client progress and authoritative completion can use different clocks. That is a good example of an innocent-looking rewrite decision with large consequences. A single neat timer would be easier to explain, but it would need evidence before replacing both clocks. Here the goal is to observe the real ordering, including interruption or rejection if it happens.",
        outcome(5, "This is the route-opening experiment. ", "The controller will now try the route-opening experiment. ") + "It asks for an approach, then attempts a door interaction. I am keeping that wording deliberate: an intended route is not proof that the door opened or that the actor crossed it. Watch the doorway and the character's position. A door can affect collision, visibility, sound and later path requests, which makes it a useful integration boundary. If a presentation helper fails before the movement request, that failure belongs in the evidence too. We need the actual outcome, not a more flattering narration.",
        outcome(6, "The sequence has reached its outside-route chapter. ", "The next chapter requests a route outside the shelter. ") + "As the camera follows, look for walls becoming transparent, objects changing their overlap and the visible world extending beyond the room. These are renderer and world-management behaviors, not just decorative polish. Bevy gives us powerful rendering facilities, but the same scene description does not guarantee the same pixels. Matching this view eventually means checking camera transforms, draw ordering, depth, masks, animation and lighting under a frozen configuration. The reference footage shows what that larger presentation target looks like; it is not footage of the Rust port.",
        outcome(7, "We are at the controlled-threat chapter. ", "A later chapter introduces a controlled threat request. ") + "The controller attempts to add one nearby zombie and direct its attention toward the player. Controlled means we know how the encounter was introduced; it does not promise an escape or an invulnerable character. Watch the space between the actors and any change in movement or orientation. Perception, navigation and attack state are separate compatibility questions. A convincing chase would not establish that their internal decisions match. We need the picture, recorded requests, states and native results together, including whatever consequence this encounter produces.",
        ("The retreat request does not produce the planned return. The character remains outside, and the later inspection confirms zero health. So we should not describe this as recovery. That failure stays in the evidence. " if facts["healthAtInspection"] == 0 else outcome(8, "Now the controller requests a retreat toward the house. ", "The next movement request is a retreat toward the house. ")) + "Movement, action state and body state do not collapse into one timer. In our selected tests, pain and temperature can alter action duration, and floating-point order matters. We preserve those details before broad scheduling changes. The useful question is why the observed outcome happened, rather than whether our intended route sounded plausible.",
        ("The inspection now confirms zero health, and the recorded inventory count is zero. This is a failed encounter, not a successful return to shelter. We can still examine the resulting state instead of replacing it with a success story. " if facts["healthAtInspection"] == 0 else outcome(9, "We have reached the inspection chapter. ", "The inspection chapter will ask for the inventory and survival state again. ")) + "What did thirst do before the encounter? Which actions actually committed? Those questions connect the visible session to differential reports. Selected Rust methods are checked against original Java bytecode and literal Lua, including edge cases. The live world, native solvers and presentation remain a much larger target.",
        outcome(10, "The controller has reached the original save request. ", "Near the end, the controller will request an original-engine save. ") + "That request is not a claim of Rust save compatibility. The original format has multiple string encodings, versioned fields, ordering, checksums and other state to preserve. Our current codec tests cover selected boundaries, not an entire interchangeable game save. A future gate must include files written by each implementation, loading in the other, and continuing with matching behavior. Until those checks exist, I will call this reference save evidence and keep the broader compatibility claim open. The distinction makes the checkpoint useful instead of misleading.",
        ("That is our research checkpoint. The original-game run ended with zero health; we are keeping the failed retreat in the evidence. " if facts["healthAtInspection"] == 0 else "That brings us to the research checkpoint. We have watched a controlled sequence in the original engine, including its rough edges. ") + "Separately, selected Rust rules are checked against real Java bytecode and literal Lua in Kahlua. That is meaningful progress, but it does not mean the Bevy client reproduces this whole game. Full save interchange, pixel equality and audio sample equality still require their own evidence. The next step is to expand verified behavior without losing those boundaries, and keep the experiments reproducible.",
    ]


def duration(path: Path) -> float:
    result = run_bounded(
        ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "json", str(path)],
        timeout_s=60,
        capture_output=True,
        text=True,
        check=True,
    )
    return float(json.loads(result.stdout)["format"]["duration"])


async def synthesize(text: str, voice: str, rate: int, path: Path) -> list[dict]:
    marks = []
    with path.open("wb") as output:
        communication = edge_tts.Communicate(text, voice, rate=f"{rate:+d}%", boundary="WordBoundary")
        async for chunk in communication.stream():
            if chunk["type"] == "audio": output.write(chunk["data"])
            elif chunk["type"] == "WordBoundary": marks.append({key: chunk[key] for key in ["offset", "duration", "text"]})
    if not path.stat().st_size: raise ValueError("TTS produced no audio")
    return marks


def stamp(seconds: float) -> str:
    milliseconds = max(0, round(seconds * 1000))
    return f"{milliseconds//3600000:02d}:{milliseconds//60000%60:02d}:{milliseconds//1000%60:02d},{milliseconds%1000:03d}"


def subtitles(cues: list[dict]) -> list[dict]:
    output = []
    for cue in cues:
        group = []
        for mark in cue["wordBoundaries"]:
            group.append(mark)
            if len(group) >= 10 or mark["text"].endswith((".", "?", "!", ";")):
                output.append({"start": cue["start"] + group[0]["offset"] / 10_000_000, "end": min(cue["start"] + cue["duration"], cue["start"] + (mark["offset"] + mark["duration"]) / 10_000_000 + 0.12), "text": " ".join(value["text"] for value in group)})
                group = []
        if group:
            mark = group[-1]
            output.append({"start": cue["start"] + group[0]["offset"] / 10_000_000, "end": min(cue["start"] + cue["duration"], cue["start"] + (mark["offset"] + mark["duration"]) / 10_000_000 + 0.12), "text": " ".join(value["text"] for value in group)})
    for index in range(len(output)-1):
        output[index]["end"] = min(output[index]["end"], output[index+1]["start"]-0.001)
    if any(value["end"] <= value["start"] for value in output):
        raise ValueError("Returned word timings do not permit valid non-overlapping captions")
    return output


async def build(args: argparse.Namespace) -> None:
    if not shutil.which("ffmpeg") or not shutil.which("ffprobe"): raise ValueError("ffmpeg and ffprobe are required")
    facts = observe(args.run_root)
    if args.require_finished and not facts["finished"]: raise ValueError("Reference walkthrough is not yet marked finished")
    if args.require_finished and facts["stagesSeen"] != list(range(12)): raise ValueError("Finished log does not contain all twelve chapter markers")
    offset, alignment_source = args.timeline_offset, "explicit command-line offset"
    if offset is None:
        offset, alignment_source = 0.0, "controller origin; video origin unavailable"
        status_path = args.run_root / "video-status.json"
        if status_path.exists() and facts["controllerStartedAtMillis"] is not None:
            status = json.loads(status_path.read_text(encoding="utf-8"))
            if status.get("startedAtMillis"):
                offset = (facts["controllerStartedAtMillis"] - status["startedAtMillis"]) / 1000
                alignment_source = "controller start minus native video start from local timestamps"
    if TIMES[0]+1.2+offset < 0: raise ValueError("Video origin would truncate the opening voice; choose a reviewed offset")
    args.output_root.mkdir(parents=True, exist_ok=True)
    texts, cues = commentary(facts), []
    for index, text in enumerate(texts):
        start = TIMES[index] + 1.2 + offset
        available = (TIMES[index+1] + 0.2 + offset if index < 11 else args.timeline_seconds-0.5) - start
        rate = args.rate
        for attempt in range(5):
            digest = hashlib.sha256(f"{args.voice}|{rate}|{text}".encode()).hexdigest()[:16]
            path = args.output_root / f"{index:02d}-{digest}.mp3"
            marks_path = path.with_suffix(".words.json")
            if path.exists() and marks_path.exists(): marks = json.loads(marks_path.read_text(encoding="utf-8"))
            else:
                marks = await synthesize(text, args.voice, rate, path)
                marks_path.write_text(json.dumps(marks, indent=2), encoding="utf-8")
            length = duration(path)
            if length <= available: break
            rate = max(rate + 5, round((100 + rate) * length / available - 100) + 2)
        else: raise ValueError(f"Chapter {index} voice does not fit its slot")
        if not marks: raise ValueError(f"Chapter {index} has no word-boundary evidence")
        cues.append({"chapter": index, "title": TITLES[index], "start": start, "duration": length, "ratePercent": rate, "text": text, "words": len(text.split()), "audio": str(path.resolve()), "wordBoundaries": marks, "stageObserved": index in facts["stagesSeen"], "stageHasLoggedError": index in facts["actionErrorStages"]})
        print(json.dumps({"chapter": index, "seconds": length, "words": len(text.split()), "rate": rate}), flush=True)
    captions = subtitles(cues)
    srt = "\n".join(f"{i+1}\n{stamp(value['start'])} --> {stamp(value['end'])}\n{value['text']}\n" for i, value in enumerate(captions))
    (args.output_root / "captions.srt").write_text(srt, encoding="utf-8")
    (args.output_root / "captions.json").write_text(json.dumps(captions, indent=2), encoding="utf-8")
    command = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y"]
    for cue in cues: command.extend(["-i", cue["audio"]])
    filters = [f"[{i}:a]aresample=48000,adelay={round(cue['start']*1000)}:all=1[a{i}]" for i, cue in enumerate(cues)]
    filters.append("".join(f"[a{i}]" for i in range(len(cues))) + f"amix=inputs={len(cues)}:normalize=0,apad,atrim=0:{args.timeline_seconds}[out]")
    wav = args.output_root / "narration.wav"
    command.extend(["-filter_complex", ";".join(filters), "-map", "[out]", "-ar", "48000", "-ac", "1", "-c:a", "pcm_s16le", str(wav)])
    run_bounded(command, timeout_s=300, check=True)
    mp3 = args.output_root / "narration.mp3"
    run_bounded(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(wav), "-c:a", "libmp3lame", "-b:a", "128k", str(mp3)], timeout_s=300, check=True)
    manifest = {"schemaVersion": 1, "voice": args.voice, "service": "Edge TTS; authored narration text only", "edgeTtsVersion": edge_tts.__version__, "referenceRunRoot": str(args.run_root.resolve()), "referenceFacts": facts, "timelineOffsetSeconds": offset, "alignmentSource": alignment_source, "factualStatus": "reconciled_finished_log" if facts["finished"] else "provisional_pending_final_log", "authoredCommentary": True, "originalGameFootage": True, "scriptedInputs": True, "tutorialScenario": True, "invulnerabilityClaimed": False, "notRustGameplay": True, "totalSpokenSeconds": sum(cue["duration"] for cue in cues), "totalWords": sum(cue["words"] for cue in cues), "timelineSeconds": duration(wav), "captionSegments": len(captions), "cues": cues, "wav": str(wav.resolve()), "mp3": str(mp3.resolve()), "subtitle": str((args.output_root / "captions.srt").resolve()), "wavSha256": hashlib.sha256(wav.read_bytes()).hexdigest(), "mp3Sha256": hashlib.sha256(mp3.read_bytes()).hexdigest(), "subtitleSha256": hashlib.sha256((args.output_root / "captions.srt").read_bytes()).hexdigest(), "limitations": ["Chapter logs confirm attempts and explicit errors; unlogged door/zombie/save outcomes are not declared successful", "Reference sequence is original game with scripted input and tutorial safety", "Selected differential rule checks do not establish full-game save/visual/audio parity"]}
    (args.output_root / "narration-manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(json.dumps({key: manifest[key] for key in ["factualStatus", "totalSpokenSeconds", "totalWords", "timelineSeconds", "captionSegments", "wav", "subtitle"]}), flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-root", type=Path, required=True)
    parser.add_argument("--output-root", type=Path, required=True)
    parser.add_argument("--voice", default="en-US-GuyNeural")
    parser.add_argument("--rate", type=int, default=-8)
    parser.add_argument("--timeline-offset", type=float, help="Override controller-to-video origin offset; auto-detected from video-status otherwise")
    parser.add_argument("--timeline-seconds", type=float, default=480)
    parser.add_argument("--require-finished", action="store_true")
    asyncio.run(build(parser.parse_args()))


if __name__ == "__main__": main()
