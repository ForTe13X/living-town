"""Cut two fixed-clock native shop tours at their photographed views and action samples.

Requires FFmpeg, FFprobe, Pillow, NumPy and matching walkthrough.mp4, shop-flat-tour.json,
shop-flat-audio-clock.json, invocation.json and native PNGs in each supplied capture directory.

    python tools/capture/edit_gallery_film.py --direct local/evidence/v38-gallery-final-direct \
        --hall local/evidence/v38-gallery-final-hall --output local/evidence/v38-gallery-film
"""

import argparse
import hashlib
import json
import sys
import tempfile
import textwrap
import wave
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded

import numpy as np
from PIL import Image, ImageDraw, ImageFont

FPS = 30
RATE = 24_000
FRAME_SAMPLES = RATE // FPS
TITLE = "Above the shop"


def run(args, timeout_s=300):
    return run_bounded([str(a) for a in args], timeout_s=timeout_s, capture_output=True, check=True).stdout


def probe(path):
    return json.loads(run(["ffprobe", "-v", "error", "-show_streams", "-of", "json", path]))["streams"]


def thumbnails(path, width=80, height=50):
    data = run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            path,
            "-map",
            "0:v:0",
            "-vf",
            f"scale={width}:{height}:flags=area",
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ]
    )
    return np.frombuffer(data, dtype=np.uint8).reshape(-1, height, width, 3)


def pcm(path, stream="0:a:0"):
    return run(["ffmpeg", "-v", "error", "-i", path, "-map", stream, "-f", "s16le", "-"])


def match_views(directory, views, frames):
    """Globally fit the ordered native stills to distinct instants in the decoded film."""
    pictures = frames.astype(np.float32)
    errors = []
    for view in views:
        with Image.open(directory / view["image"]) as image:
            small = image.convert("RGB").resize((80, 50), Image.Resampling.BOX)
        errors.append(np.abs(pictures - np.asarray(small)).mean(axis=(1, 2, 3)))
    cost = errors[0]
    back = []
    # Consecutive photographed stages are held at least this far apart by the tour.
    spacing = FPS // 2
    for error in errors[1:]:
        best = np.minimum.accumulate(cost)
        back.append(np.maximum.accumulate(np.where(cost == best, np.arange(len(cost)), 0)))
        cost = error + np.pad(best[:-spacing], (spacing, 0), constant_values=1e10)
    i = int(cost.argmin())
    picks = [i]
    for earlier in reversed(back):
        i = int(earlier[i - spacing])
        picks.append(i)
    matches = {}
    for view, i, error in zip(views, reversed(picks), errors):
        distance = float(error[i])
        if distance > 8:
            raise ValueError(
                f"Staging screenshot differs from movie at {view['image']} ({distance:.2f}/255)"
            )
        matches[Path(view["image"]).stem] = {"frame": i, "meanRGBError": round(distance, 3)}
    return matches


class Take:
    def __init__(self, directory, has_hall):
        invocation = json.loads((directory / "invocation.json").read_bytes())
        if "--hide-hud" not in invocation:
            raise ValueError(f"Expected a clean capture with the field HUD hidden in {directory}")
        self.path = directory / "walkthrough.mp4"
        build = directory / "client-build.json"
        self.build = json.loads(build.read_bytes()) if build.exists() else None
        self.report = json.loads((directory / "shop-flat-tour.json").read_bytes())
        self.clock = json.loads((directory / "shop-flat-audio-clock.json").read_bytes())
        video, audio = probe(self.path)[:2]
        self.count = int(video["nb_frames"])
        if (
            video["avg_frame_rate"] != "30/1"
            or self.clock["fps"] != FPS
            or self.clock["rate"] != RATE
            or self.clock["frameSamples"] != FRAME_SAMPLES
            or not self.clock["fixedClock"]
            or self.clock["frameSlots"] != list(range(self.count))
            or self.clock["gpuReadbackSlots"] != self.clock["frameSlots"]
            or audio["codec_name"] != "alac"
            or int(audio["sample_rate"]) != RATE
        ):
            raise ValueError(
                f"Expected a native fixed 30 fps take with ordered GPU readbacks in {directory}"
            )
        topology = self.report["threeHomes"]
        if len(topology["privateDoors"]) != 3 or (topology["commonDoor"] is not None) != has_hall:
            raise ValueError(
                f"Expected the {'hall' if has_hall else 'direct'} three-home layout in {directory}"
            )
        self.sizes = (video["width"], video["height"])
        self.views = match_views(directory, self.report["views"], thumbnails(self.path))
        self.audio = pcm(self.path)
        if len(self.audio) != self.count * FRAME_SAMPLES * 2:
            raise ValueError("Native picture and sound durations disagree")

    def view(self, name):
        return self.views[name]["frame"]

    def cue(self, name, after=0, before=None):
        return next(
            c["sourceSample"] // FRAME_SAMPLES
            for c in self.clock["cues"]
            if c["cue"] == name
            and c["sourceSample"] >= after * FRAME_SAMPLES
            and (before is None or c["sourceSample"] < before * FRAME_SAMPLES)
        )

    def evidence(self):
        return {
            "file": str(self.path.resolve()),
            "sha256": hashlib.sha256(self.path.read_bytes()).hexdigest(),
            "clientBuild": self.build,
            "seed": self.report["seed"],
            "shopEntrance": self.report["business"],
            "sourceFrames": self.count,
            "matchedStills": self.views,
        }


def plan(direct, hall):
    # Keep the first sale, outdoor flight and gallery in one continuous walk.
    direct_end = direct.cue("Open", after=direct.view("05c-three-entrances")) - 3
    # The first metallic stair sound precedes the public hall door and private entrance.
    hall_start = hall.cue("MetalStairs") - 12
    # Keep the second walk continuous through the furnished rooms, save/load and exit.
    if not any(
        e["type"] == "restore" and e["at"] == hall.report["bed"] for e in hall.report["operations"]
    ):
        raise ValueError("No verified save return at the visited bed")
    clips = [("direct", 0, direct_end), ("hall", hall_start, hall.count)]
    total = sum(end - start for _, start, end in clips)
    if not 30 * FPS <= total <= 55 * FPS:
        raise ValueError(f"Tour timing changed; review programmed cuts ({total / FPS:.2f}s)")
    return clips


def timecode(frame):
    ms = round(frame * 1000 / FPS)
    return f"{ms // 3600000:02}:{ms // 60000 % 60:02}:{ms // 1000 % 60:02},{ms % 1000:03}"


def typography(name, size):
    fonts = {
        "serif": ["georgia.ttf", "DejaVuSerif.ttf", "Times New Roman.ttf"],
        "sans": ["segoeui.ttf", "DejaVuSans.ttf", "Arial.ttf"],
    }
    for family in fonts[name]:
        try:
            return ImageFont.truetype(family, size)
        except OSError:
            continue
    raise RuntimeError("Install Georgia and Segoe UI or DejaVu Serif and Sans")


def card(path, heading, detail, opening):
    title = typography("serif", 49 if opening else 36)
    text = typography("sans", 23)
    width = int(max(title.getlength(heading), text.getlength(detail))) + 65
    height = 120 if opening else 101
    ink = (33, 46, 43)
    image = Image.new("RGBA", (width, height), (247, 241, 226, 246))
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, 4, height), fill=(126, 76, 51))
    draw.text((29, 16), heading, font=title, fill=ink, anchor="lt")
    draw.text((30, 81 if opening else 65), detail, font=text, fill=(58, 67, 62), anchor="lt")
    image.save(path)


def describe(direct, hall, clips):
    first = clips[0][2]
    total = first + clips[1][2] - clips[1][1]

    def hall_frame(frame):
        return first + frame - clips[1][1]

    restored = hall_frame(hall.view("07-restored-flat"))
    kitchen = hall_frame(hall.view("06a-flat-kitchen"))

    gate = hall_frame(
        hall.cue(
            "Open", after=hall.view("05a-common-entrance") - 8, before=hall.view("05b-common-hall") + 8
        )
    )
    private = hall_frame(hall.cue("Open", after=hall.view("05c-three-entrances")))
    deck = direct.cue("MetalStairs") + 6
    descent = hall_frame(hall.cue("MetalStairs", after=hall.view("07-restored-flat")))
    cards = [
        (6, 111, TITLE, "Two shops, three upstairs homes in each", True),
        (
            deck,
            min(first - 3, deck + 105),
            "The open gallery",
            "Three front doors face the rear court.",
            False,
        ),
        (
            first + 5,
            min(private - 10, first + 124),
            "Behind a common door",
            "The second shop has an indoor hall.",
            False,
        ),
        (
            restored - 10,
            min(restored + 54, hall_frame(hall.view("07a-flat-from-hall-reclosed")) - 30),
            "Back in the bedroom",
            "The save returns to the same upstairs flat.",
            False,
        ),
    ]
    captions = [
        (
            0,
            min(110, direct.view("03-closed-business")),
            "A shopfront at street level. Footsteps lead through the sales floor.",
        ),
        (
            direct.view("03-closed-business") + 4,
            direct.view("03b-rear-turn"),
            "The shop door closes. The walker follows the outside wall.",
        ),
        (direct.view("03b-rear-turn") + 1, deck + 36, "Metal steps lead to the rear gallery."),
        (deck + 37, first - 2, "Three separate upstairs doors open directly onto the gallery."),
        (first + 2, gate + 24, "At a second shop, the stairs lead to a common door. It opens."),
        (gate + 25, private - 2, "The enclosed hallway serves three flats with separate entrances."),
        (
            private,
            private + 51,
            "From the same place in the hall, the walker opens a private door.",
        ),
        (
            private + 52,
            kitchen - 6,
            "Inside the flat, the walker crosses the living area and enters the bedroom.",
        ),
        (kitchen - 5, restored - 2, "The kitchen and bathroom are both inside this flat."),
        (
            restored + 1,
            min(restored + 118, descent - 2),
            "The game loads the save in the same bedroom, with the flat door closed.",
        ),
        (descent - 15, total - 1, "The walker descends the metal stair and returns to the street."),
    ]
    return cards, captions


def render(sources, clips, cards, captions, output, scratch):
    srt = output / "above-the-shop.srt"
    srt.write_text(
        "\n\n".join(
            f"{i}\n{timecode(a)} --> {timecode(b)}\n{textwrap.fill(text, width=44)}"
            for i, (a, b, text) in enumerate(captions, 1)
        )
        + "\n",
        encoding="utf-8",
    )
    source_audio = b"".join(
        sources[key].audio[a * FRAME_SAMPLES * 2 : b * FRAME_SAMPLES * 2] for key, a, b in clips
    )
    wavefile = scratch / "native.wav"
    with wave.open(str(wavefile), "wb") as wav:
        wav.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
        wav.writeframes(source_audio)
    args = [
        "ffmpeg",
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-filter_complex_threads",
        "2",
        "-i",
        sources["direct"].path,
        "-i",
        sources["hall"].path,
        "-i",
        wavefile,
        "-i",
        srt,
    ]
    graph = []
    for i, (key, a, b) in enumerate(clips):
        stream = 0 if key == "direct" else 1
        graph.append(f"[{stream}:v]trim=start_frame={a}:end_frame={b},setpts=PTS-STARTPTS[v{i}]")
    graph.append("".join(f"[v{i}]" for i in range(len(clips))) + f"concat=n={len(clips)}:v=1:a=0[base]")
    previous = "base"
    for i, (a, b, heading, detail, opening) in enumerate(cards):
        tile = scratch / f"text-{i}.png"
        card(tile, heading, detail, opening)
        args += ["-loop", "1", "-framerate", str(FPS), "-t", f"{(b - a) / FPS:.9f}", "-i", tile]
        graph.append(
            f"[{4 + i}:v]format=rgba,fade=t=in:s=0:n=6:alpha=1,"
            f"fade=t=out:s={b - a - 6}:n=6:alpha=1,setpts=PTS+{a}/{FPS}/TB[card{i}]"
        )
        graph.append(f"[{previous}][card{i}]overlay=x=48:y=H-h-44:eof_action=pass:repeatlast=0[out{i}]")
        previous = f"out{i}"
    movie = output / "above-the-shop.mp4"
    args += [
        "-filter_complex",
        ";".join(graph),
        "-map",
        f"[{previous}]",
        "-map",
        "2:a",
        "-map",
        "2:a",
        "-map",
        "3:s",
        "-c:v",
        "libx264",
        "-crf",
        "17",
        "-preset",
        "medium",
        "-threads:v",
        "4",
        "-pix_fmt",
        "yuv420p",
        "-fps_mode:v",
        "passthrough",
        "-c:a:0",
        "aac",
        "-b:a:0",
        "128k",
        "-c:a:1",
        "alac",
        "-disposition:a:0",
        "default",
        "-disposition:a:1",
        "0",
        "-metadata:s:a:0",
        "handler_name=Game audio",
        "-metadata:s:a:1",
        "handler_name=Lossless game audio",
        "-c:s",
        "mov_text",
        "-metadata:s:s:0",
        "language=eng",
        "-disposition:s:0",
        "0",
        "-metadata",
        f"title={TITLE}",
        "-movflags",
        "+faststart",
        movie,
    ]
    run(args)
    if pcm(movie, "0:a:1") != source_audio:
        raise ValueError("Lossless output soundtrack differs from the native sample edit")
    return movie, hashlib.sha256(source_audio).hexdigest()


def audible_actions(sources, clips):
    output_sample = 0
    actions = []
    for take, start, stop in clips:
        for cue in sources[take].clock["cues"]:
            sample = cue["sourceSample"]
            if (
                cue["cue"] in {"Open", "Close", "MetalStairs", "Stairs"}
                and start * FRAME_SAMPLES <= sample < stop * FRAME_SAMPLES
            ):
                actions.append(
                    {
                        "cue": cue["cue"],
                        "take": take,
                        "sourceSample": sample,
                        "outputSample": output_sample + sample - start * FRAME_SAMPLES,
                    }
                )
        output_sample += (stop - start) * FRAME_SAMPLES
    return actions


def compare_picture(movie, sources, clips):
    """Check every encoded frame against the same instant in its native take."""
    inputs = {key: thumbnails(take.path) for key, take in sources.items()}
    selected = np.concatenate([inputs[key][a:b] for key, a, b in clips])
    decoded = thumbnails(movie)
    if decoded.shape != selected.shape:
        raise ValueError("Final movie differs in length from the source intervals")
    # The four editorial cards occupy the lower-left of the frame.
    mask = np.ones(selected.shape[1:3], dtype=bool)
    mask[38:, :33] = False
    difference = np.abs(decoded.astype(np.int16) - selected.astype(np.int16))
    errors = difference[:, mask].mean(axis=(1, 2))
    if errors.max() > 4:
        raise ValueError(
            f"Source-frame alignment failed (maximum mean RGB error {errors.max():.3f}/255)"
        )
    return {
        "framesChecked": len(decoded),
        "reducedRaster": [80, 50],
        "excludedLowerLeft": {"fromRow": 38, "throughColumn": 32},
        "meanRGBError": round(float(errors.mean()), 4),
        "maximumFrameMeanRGBError": round(float(errors.max()), 4),
        "sourceScale": 255,
    }


def contact_sheet(movie, sources, clips, output):
    images = thumbnails(movie, 320, 200)
    # Select actual exported movie frames: two sides of the same stationary
    # doorway action, then the separately furnished rooms and the restored state.
    stages = {
        "direct": [
            ("01-business-frontage", "Shopfront"),
            ("02-sales-floor", "Sales floor"),
            ("03a-side-lane", "Side lane"),
            ("04-stair-foot", "Rear stair"),
            ("05c-three-entrances", "Open gallery"),
        ],
        "hall": [
            ("05a-common-entrance", "Common door"),
            ("05b-common-hall", "Hall"),
            ("05d-flat-from-hall-shut", "Private door shut"),
            ("05e-flat-from-hall-open", "Same doorway open"),
            ("05b-private-latch", "Inside the flat"),
            ("06-furnished-flat", "Bedroom"),
            ("06a-flat-kitchen", "Kitchen"),
            ("06b-private-bath", "Bathroom"),
            ("07-restored-flat", "Restored bedroom"),
            ("07a-flat-from-hall-reclosed", "Private door reclosed"),
            ("08-back-on-street", "Back on the street"),
        ],
    }
    targets = []
    offset = 0
    for take, a, b in clips:
        for stage, label in stages[take]:
            at = sources[take].view(stage)
            if a <= at < b:
                frame = at - a + offset
                if stage == "01-business-frontage":
                    frame = max(frame, 32)
                targets.append((frame, label))
        offset += b - a
    sheet = Image.new("RGB", (4 * 320, ((len(targets) + 3) // 4) * 226), (246, 241, 229))
    draw = ImageDraw.Draw(sheet)
    font = typography("sans", 15)
    for i, (t, label) in enumerate(targets):
        x, y = i % 4 * 320, i // 4 * 226
        sheet.paste(Image.fromarray(images[t]), (x, y))
        draw.text(
            (x + 10, y + 203),
            f"{t // FPS:02d}.{t % FPS * 100 // FPS:02d} s   {label}",
            fill=(44, 52, 48),
            font=font,
        )
    sheet.save(output / "contact-sheet.jpg", quality=93)


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--direct", type=Path, required=True)
    args.add_argument("--hall", type=Path, required=True)
    args.add_argument("--output", type=Path, required=True)
    opts = args.parse_args()
    opts.output.mkdir(parents=True, exist_ok=True)
    direct, hall = Take(opts.direct, False), Take(opts.hall, True)
    if direct.sizes != hall.sizes:
        raise ValueError("Expected matching native raster dimensions")
    clips = plan(direct, hall)
    cards, captions = describe(direct, hall, clips)
    sources = {"direct": direct, "hall": hall}
    n = sum(b - a for _, a, b in clips)
    with tempfile.TemporaryDirectory(dir=opts.output) as tmp:
        scratch = Path(tmp)
        staged = scratch / "export"
        staged.mkdir()
        movie, pcm_hash = render(sources, clips, cards, captions, staged, scratch)
        streams = probe(movie)
        if int(streams[0]["nb_frames"]) != n or streams[0]["avg_frame_rate"] != "30/1":
            raise ValueError("Final video cadence differs from selected native frames")
        report = {
            "title": TITLE,
            "fps": FPS,
            "decodedPicture": compare_picture(movie, sources, clips),
            "dimensions": direct.sizes,
            "frames": n,
            "durationSeconds": n / FPS,
            "audio": {
                "sampleRate": RATE,
                "samples": n * FRAME_SAMPLES,
                "losslessSourcePcmSha256": pcm_hash,
                "default": "AAC",
                "alternate": "ALAC, independently compared sample for sample",
            },
            "inputs": {key: take.evidence() for key, take in sources.items()},
            "sourceIntervals": [{"take": k, "firstFrame": a, "endExclusive": b} for k, a, b in clips],
            "audibleDoorAndStairActions": audible_actions(sources, clips),
            "titleOverlays": [
                {"firstFrame": a, "endExclusive": b, "title": t, "detail": d} for a, b, t, d, _ in cards
            ],
            "sha256": hashlib.sha256(movie.read_bytes()).hexdigest(),
        }
        (staged / "edit.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        contact_sheet(movie, sources, clips, staged)
        for deliverable in staged.iterdir():
            deliverable.replace(opts.output / deliverable.name)
    movie = opts.output / "above-the-shop.mp4"
    print(f"{n} native frames, {n / FPS:.2f}s, {n * FRAME_SAMPLES} verified native PCM samples: {movie}")


if __name__ == "__main__":
    main()
