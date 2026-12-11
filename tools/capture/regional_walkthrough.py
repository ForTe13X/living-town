"""Record an ordinary playable regional itinerary and join intact native scenes at 1x.

From the repository root:
    py -3 tools/capture/regional_walkthrough.py capture target/release/sandbox.exe local/evidence/regional-film
    py -3 tools/capture/regional_walkthrough.py edit local/evidence/regional-film
"""

import argparse
import concurrent.futures
import hashlib
import io
import itertools
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import bounded_workers, run_bounded

ROOT = Path(__file__).resolve().parents[2]
FPS = 30
RATE = 24000
# Each visit discovers a site in its own seeded world. Interior tours use normal movement
# and doors. Market and gallery tours additionally exercise their scenario-specific actions.
VISITS = [
    ("woodland", "Woodland trail", 42, 26, "woodland"),
    ("wetland", "Along the marsh", 731, 24, "wetland"),
    ("park", "The neighborhood green", 97, 30, "park"),
    ("home", "Inside a neighborhood home", 191, 34, "home"),
    (
        "neighborhood-shop",
        "A shop on a residential street",
        42,
        32,
        "neighborhood-shop",
    ),
    ("market", "Stock, lunch and a delivery", 31122026, 0, "market"),
    ("social", "Meeting a familiar neighbor", 97, 18, "grocery"),
    ("bank", "Inside the neighborhood bank", 42, 34, "bank"),
    ("cinema", "An afternoon at the cinema", 42, 42, "cinema"),
    ("hospital", "Rooms of a community hospital", 97, 38, "hospital"),
    ("orchard", "Picking the orchard that supplies the cannery", 191, 20, "orchard"),
    ("mill", "A shift at the textile mill", 191, 60, "textile-mill"),
    ("wood", "From the saw to the planer", 191, 44, "wood-products"),
    ("food", "Food production and storage", 191, 44, "food-processing"),
    ("hotel", "From the hotel lobby upstairs", 7021, 34, "hotel"),
    ("inn", "The hotel dining room and guest wing", 42, 0, "dining-hotel"),
    ("flat", "From the street to a private flat", 31122026, 0, "flat"),
]


def run(args, **kwargs):
    timeout_s = kwargs.pop("timeout", kwargs.pop("timeout_s", 300))
    return run_bounded([str(x) for x in args], timeout_s=timeout_s, check=True, **kwargs)


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf8")


def sha(path):
    with path.open("rb") as data:
        return hashlib.file_digest(data, "sha256").hexdigest()


def probe(path):
    return json.loads(
        run(
            [
                "ffprobe",
                "-v",
                "error",
                "-show_streams",
                "-show_format",
                "-of",
                "json",
                path,
            ],
            capture_output=True,
        ).stdout
    )


def capture(binary, root, visit, seed, assets, checkpoint):
    key, title, default_seed, seconds, kind = visit
    seed = seed if seed is not None else default_seed
    out = root / "raw" / key
    out.mkdir(parents=True, exist_ok=True)
    raw = out / "native.mp4"
    args = [
        binary,
        "--seed",
        seed,
        "--kit",
        "survey",
        "--hide-hud",
        "--capture",
        out,
        "--record",
        raw,
        "--capture-fixed",
        "--record-fps",
        FPS,
        "--save",
        out / "checkpoint.json",
    ]
    checkpoint_digest = None
    if checkpoint:
        if not seconds:
            raise ValueError("A saved start requires an ordinary site walkthrough")
        if read(checkpoint)["seed"] != seed:
            raise ValueError("Seed differs from the saved start")
        checkpoint_digest = sha(checkpoint)
        replay = out / "start.json"
        if replay.exists() and sha(replay) != checkpoint_digest:
            raise ValueError("Existing start differs")
        if not replay.exists():
            shutil.copyfile(checkpoint, replay)
        args[-1] = replay
        args.extend(["--resume", "--walkthrough", seconds])
    elif kind == "flat":
        args.extend(
            ["--shop-flat-demo", "gallery-living", "--shop-flat-at", -52345, 100151]
        )
    elif kind == "dining-hotel":
        args.extend(["--hall-hotel-demo", "dining", "--hall-hotel-at", -27512, 221857])
    elif kind == "market":
        args.append("--market-demo")
    else:
        args.extend(["--visit", kind, "--walkthrough", seconds])
    digest = sha(binary)
    receipt = out / "source.json"
    if receipt.exists():
        prev = read(receipt)
        if (
            prev["client_sha256"] == digest
            and prev.get("start_sha256") == checkpoint_digest
            and prev["argv"] == list(map(str, args))
            and prev["movie_sha256"] == sha(raw)
        ):
            print("Verified previous", key, flush=True)
            return
        raise ValueError(
            f"{out} contains another capture. Choose a fresh output directory."
        )
    start = time.monotonic()
    print("Recording", title, flush=True)
    with (out / "game.log").open("wb") as log:
        run(
            args,
            cwd=assets,
            env={**os.environ, "RUST_LOG": "warn", "BEVY_ASSET_ROOT": str(assets)},
            stdout=log,
            stderr=subprocess.STDOUT,
            timeout=1800,
        )
    info = probe(raw)
    video = next(s for s in info["streams"] if s["codec_type"] == "video")
    frames = int(video["nb_frames"])
    if video["avg_frame_rate"] != "30/1" or (video["width"], video["height"]) != (
        1440,
        900,
    ):
        raise ValueError(f"Unexpected capture format: {raw}")
    clock = next(p for p in out.glob("*clock.json"))
    cues = read(clock)
    if (
        cues["frameSlots"] != list(range(frames))
        or len(cues["gpuReadbackSlots"]) != frames
    ):
        raise ValueError(f"Invalid native clock: {clock}")
    witness = {}
    if seconds:
        walk = read(out / "walkthrough.json")
        if (
            walk["cardinalSteps"] < 10
            or len({(p["x"], p["y"]) for p in walk["trail"]}) < 6
        ):
            raise ValueError(
                f"Missing traversal at {key}: {walk['cardinalSteps']} steps"
            )
        observation = read(out / "world-observation.json")
        if not observation["save_round_trip"]:
            raise ValueError(f"Save round trip failed at {key}")
        witness = {
            "steps": walk["cardinalSteps"],
            "distinct_ground_positions": len({(p["x"], p["y"]) for p in walk["trail"]}),
            "actions": [e for e in walk["events"] if e["action"] != "walk"],
        }
    write(
        receipt,
        {
            "title": title,
            "visit": kind,
            "seed": seed,
            "frames": frames,
            "native_cues": len(cues["cues"]),
            "movie_sha256": sha(raw),
            "client_sha256": digest,
            "start_sha256": checkpoint_digest,
            "argv": list(map(str, args)),
            "wall_seconds": round(time.monotonic() - start, 2),
            "gameplay": witness,
        },
    )
    print("Recorded", key, f"{frames / FPS:.2f}s", flush=True)


def pcm(path, selector):
    p = run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            path,
            "-map",
            selector,
            "-c:a",
            "pcm_s16le",
            "-f",
            "s16le",
            "-",
        ],
        capture_output=True,
    )
    return p.stdout


def frame_hashes(path):
    out = run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            path,
            "-map",
            "0:v:0",
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "framehash",
            "-hash",
            "sha256",
            "-",
        ],
        capture_output=True,
    ).stdout.decode()
    return [
        line.split(",")[-1].strip()
        for line in out.splitlines()
        if not line.startswith("#") and "," in line
    ]


def clock_text(frames):
    ms = round(frames * 1000 / FPS)
    return (
        f"{ms // 3600000:02}:{ms // 60000 % 60:02}:{ms // 1000 % 60:02},{ms % 1000:03}"
    )


def chapter_sheet(root, chapters, still_times=None):
    from PIL import Image, ImageDraw, ImageFont

    width, height, gap = 512, 320, 16
    cols = 3
    rows = (len(chapters) + cols - 1) // cols
    canvas = Image.new(
        "RGB", (cols * (width + gap) + gap, rows * (height + 68) + gap), "#f4f1e9"
    )
    draw = ImageDraw.Draw(canvas)
    try:
        font = ImageFont.truetype("DejaVuSans.ttf", 20)
    except OSError:
        font = ImageFont.load_default(size=20)
    for i, c in enumerate(chapters):
        folder = Path(c["source"]).parent
        walk = folder / "walkthrough.json"
        frame = (c["end_frame"] - c["start_frame"]) // 2
        if walk.exists():
            actions = read(walk)["events"]
            highlight = None
            delay = 0.35
            for action, offset in [
                ("watch projection", 5),
                ("greeting", 0.4),
                ("bank deposit", 0.4),
                ("harvest", 1),
                ("machine", 0.8),
            ]:
                highlight = next((e for e in actions if e["action"] == action), None)
                if highlight:
                    delay = offset
                    break
            if not highlight:
                highlight = next(
                    (e for e in reversed(actions) if e["action"] == "take"), None
                )
            if folder.name == "wetland":
                frame = 3 * FPS
            if highlight:
                frame = min(
                    c["end_frame"] - c["start_frame"] - 1,
                    round((highlight["time"] + delay) * FPS),
                )
        if still_times and folder.name in still_times:
            frame = round(still_times[folder.name] * FPS)
            if not 0 <= frame < c["end_frame"] - c["start_frame"]:
                raise ValueError(f"Poster picture outside the {folder.name} chapter.")
        clip = run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-ss",
                str(frame / FPS),
                "-i",
                c["source"],
                "-frames:v",
                1,
                "-vf",
                f"scale={width}:{height}",
                "-c:v",
                "png",
                "-f",
                "image2pipe",
                "-",
            ],
            capture_output=True,
        ).stdout
        with Image.open(io.BytesIO(clip)) as im:
            x = gap + (i % cols) * (width + gap)
            y = gap + (i // cols) * (height + 68)
            canvas.paste(im.convert("RGB"), (x, y))
            secs = c["start_frame"] // FPS
            draw.text(
                (x, y + height + 9),
                f"{secs // 60}:{secs % 60:02}   {c['title']}",
                font=font,
                fill="#23332f",
            )
    canvas.save(root / "region-chapters.jpg", quality=92, subsampling=0)


def production_events(samples):
    labels = {
        "wind": "The winder turns raw fiber into a spool.",
        "weave": "The loom weaves a spool into cloth.",
        "saw": "The head saw cuts timber into a rough board.",
        "plane": "The planer finishes a rough board.",
        "cook": "The kettle cooks an apple into fruit mash.",
        "fill": "The filling line packs fruit mash into preserves.",
    }
    seen = set()
    for previous, current in itertools.pairwise(samples):
        for recipe, count in current["production"].items():
            if recipe not in seen and count > previous["production"].get(recipe, 0):
                seen.add(recipe)
                yield {
                    "time": current["time"],
                    "action": "production",
                    "details": {"label": labels[recipe]},
                }


def edit(root, only, save_fix=None):
    sources = [root / "raw" / v[0] for v in VISITS if not only or v[0] in only]
    files = [d / "native.mp4" for d in sources]
    receipts = [read(d / "source.json") for d in sources]
    chapters = []
    cut = 0
    for path, r in zip(files, receipts, strict=True):
        if r["movie_sha256"] != sha(path):
            raise ValueError(f"Source changed: {path}")
        chapters.append(
            {
                "title": r["title"],
                "start_frame": cut,
                "end_frame": cut + r["frames"],
                "source": str(path),
                "seed": r["seed"],
            }
        )
        cut += r["frames"]
    if cut < 300 * FPS:
        raise ValueError("Less than five minutes of original gameplay.")
    provenance = None
    if save_fix is not None:
        provenance = read(save_fix)
        if not provenance["reason"] or not provenance["revision"]:
            raise ValueError(
                "A save fix must identify the source revision and the cause of the retake."
            )
        if not set(provenance["chapters"]) <= {folder.name for folder in sources}:
            raise ValueError("An approved retake is absent from the edit.")
        for folder, receipt in zip(sources, receipts, strict=True):
            key = (
                "fixed_sha256"
                if folder.name in provenance["chapters"]
                else "original_sha256"
            )
            if receipt["client_sha256"] != provenance[key]:
                raise ValueError(f"Unexpected native client for {folder.name}")
    elif len({r["client_sha256"] for r in receipts}) != 1:
        raise ValueError(
            "Record all chapters using the same client, or provide an explicit save-fix receipt."
        )
    captions = root / "a-walk-through-the-region.srt"
    caption_rows = []
    for folder, c in zip(sources, chapters, strict=True):
        first = c["start_frame"]
        caption_rows.append((first, first + 90, c["title"]))
        previous = first
        walk = folder / "walkthrough.json"
        if walk.exists():
            trace = read(walk)
            events = trace["events"] + list(production_events(trace.get("people", [])))
            for event in sorted(events, key=lambda event: event["time"]):
                frame = first + round(event["time"] * FPS)
                if frame + 2 * FPS > c["end_frame"]:
                    continue
                if frame < previous + 5 * FPS:
                    if event["action"] not in {
                        "harvest",
                        "greeting",
                        "bank deposit",
                        "watch projection",
                    }:
                        continue
                    if caption_rows[-1][2] == c["title"]:
                        caption_rows[-1] = (
                            first,
                            max(first + 1, frame - 1),
                            c["title"],
                        )
                    elif frame < caption_rows[-1][1]:
                        continue
                details = event["details"]
                label = None
                if event["action"] == "ascend":
                    label = f"The stair leads from floor {details['level']} to floor {details['level'] + 1}."
                elif event["action"] == "take":
                    label = (
                        f"{details['item']} taken from the {details['role'].lower()}."
                    )
                elif event["action"] == "harvest":
                    cargo = details["waybill"]
                    label = f"Picked one {details['item']}. The farm has shipped {cargo['quantity']} to the factory."
                elif event["action"] == "greeting":
                    label = f"{details['a']} and {details['b']} greet each other."
                elif event["action"] == "bank deposit":
                    label = f"{details['item'].capitalize()} deposited in a safe-deposit drawer."
                elif event["action"] == "watch projection":
                    label = (
                        "The projector plays a film recorded in the regional wetland."
                    )
                elif event["action"] == "production":
                    label = details["label"]
                elif event["action"] == "machine":
                    name = {"HeadSaw": "head saw", "FillingLine": "filling line"}.get(
                        details["kind"], details["kind"].lower()
                    )
                    label = f"At the {name} operator station."
                if label:
                    caption_rows.append((frame, frame + 2 * FPS, label))
                    previous = frame
    captions.write_text(
        "\n\n".join(
            f"{i}\n{clock_text(begin)} --> {clock_text(end)}\n{label}"
            for i, (begin, end, label) in enumerate(caption_rows, 1)
        )
        + "\n",
        encoding="utf8",
    )
    output = root / "a-walk-through-the-region.mp4"
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        tmp = Path(tmp)
        concat = tmp / "chapters.ffconcat"
        # The concat demuxer otherwise uses audio container rounding to shift later frames.
        concat.write_text(
            "ffconcat version 1.0\n"
            + "".join(
                f"file '{p.resolve().as_posix().replace(chr(39), chr(39) + chr(92) + chr(39) + chr(39))}'\nduration {r['frames'] / FPS:.9f}\n"
                for p, r in zip(files, receipts, strict=True)
            ),
            encoding="utf8",
        )
        metadata = tmp / "chapters.ffmeta"
        metadata.write_text(
            ";FFMETADATA1\ntitle=A walk through the region\n"
            + "".join(
                f"[CHAPTER]\nTIMEBASE=1/30\nSTART={c['start_frame']}\nEND={c['end_frame']}\ntitle={c['title']}\n"
                for c in chapters
            ),
            encoding="utf8",
        )
        audio = b"".join(pcm(p, "0:a:0") for p in files)
        if len(audio) != cut * RATE // FPS * 2:
            raise ValueError("Source video/audio clocks differ")
        wav = tmp / "native.pcm"
        wav.write_bytes(audio)
        run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-y",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
                concat,
                "-f",
                "s16le",
                "-ar",
                RATE,
                "-ac",
                1,
                "-i",
                wav,
                "-i",
                captions,
                "-i",
                metadata,
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-map",
                "1:a:0",
                "-map",
                "2:s:0",
                "-map_metadata",
                "3",
                "-map_chapters",
                "3",
                "-c:v",
                "copy",
                "-c:a:0",
                "aac",
                "-b:a:0",
                "96k",
                "-c:a:1",
                "alac",
                "-c:s",
                "mov_text",
                "-metadata:s:a:0",
                "title=Game audio",
                "-metadata:s:a:1",
                "title=Lossless game audio",
                "-metadata:s:s:0",
                "language=eng",
                "-movflags",
                "+faststart",
                output,
            ]
        )
    if pcm(output, "0:a:1") != audio:
        raise ValueError("Edited audio differs from the native source samples.")
    print("Comparing all decoded native frames", flush=True)
    native = []
    for path in files:
        native.extend(frame_hashes(path))
    decoded = frame_hashes(output)
    if len(decoded) != cut or decoded != native:
        raise ValueError("Edited picture differs from a source frame.")
    write(
        root / "walkthrough-verification.json",
        {
            "frames": cut,
            "duration_seconds": cut / FPS,
            "fps": FPS,
            "native_pcm_samples": len(audio) // 2,
            "pcm_sha256": hashlib.sha256(audio).hexdigest(),
            "ordered_decoded_frame_hashes_sha256": hashlib.sha256(
                "".join(decoded).encode()
            ).hexdigest(),
            "exact_decoded_source_frames": len(decoded),
            "movie_sha256": sha(output),
            "chapters": chapters,
            "sources": receipts,
            "save_fix": provenance,
        },
    )
    chapter_sheet(root, chapters)
    print(output, cut / FPS, "seconds", flush=True)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    sub = cli.add_subparsers(dest="action", required=True)
    grab = sub.add_parser("capture")
    grab.add_argument("binary", type=Path)
    grab.add_argument("root", type=Path)
    grab.add_argument(
        "--starts",
        type=Path,
        help="Directory of optional <chapter>.json native checkpoints",
    )
    grab.add_argument(
        "--assets", type=Path, default=ROOT, help="Project containing assets/"
    )
    grab.add_argument("--only", choices=[v[0] for v in VISITS], nargs="+")
    grab.add_argument(
        "--checkpoint", type=Path, help="Local saved position for one chapter"
    )
    grab.add_argument("--seed", type=int, help="Override one chapter's seed")
    grab.add_argument("--jobs", type=int, choices=(1, 2, 3), default=1)
    cut = sub.add_parser("edit")
    cut.add_argument("root", type=Path)
    cut.add_argument(
        "--save-fix",
        type=Path,
        help="Provenance JSON for chapters retaken after a save validator fix",
    )
    cut.add_argument("--only", choices=[v[0] for v in VISITS], nargs="+")
    sheet = sub.add_parser(
        "sheet", help="Rebuild the chapter index with reviewed source-frame times"
    )
    sheet.add_argument("root", type=Path)
    sheet.add_argument(
        "times",
        type=Path,
        help="JSON mapping chapter keys to seconds within their native clip",
    )
    opt = cli.parse_args()
    if opt.action == "sheet":
        root = opt.root.resolve()
        chapter_sheet(
            root,
            read(root / "walkthrough-verification.json")["chapters"],
            read(opt.times),
        )
    elif opt.action == "edit":
        edit(opt.root.resolve(), opt.only, opt.save_fix)
    else:
        selected = [v for v in VISITS if not opt.only or v[0] in opt.only]
        if (opt.seed is not None or opt.checkpoint) and len(selected) != 1:
            cli.error("--seed applies to one --only chapter")
        with concurrent.futures.ThreadPoolExecutor(max_workers=bounded_workers(opt.jobs)) as pool:
            jobs = [
                pool.submit(
                    capture,
                    opt.binary.resolve(),
                    opt.root.resolve(),
                    v,
                    opt.seed,
                    opt.assets.resolve(),
                    opt.checkpoint
                    or (
                        opt.starts / f"{v[0]}.json"
                        if opt.starts and (opt.starts / f"{v[0]}.json").is_file()
                        else None
                    ),
                )
                for v in selected
            ]
            for future in concurrent.futures.as_completed(jobs):
                future.result()


if __name__ == "__main__":
    main()
