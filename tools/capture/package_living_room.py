"""Package a native gallery-living tour with English subtitles and chapter stops.

    python tools/capture/package_living_room.py local/evidence/v39-seated-gallery

Requires FFmpeg, FFprobe, Pillow and NumPy. The source video passes through unchanged.
"""

import argparse
import sys
import tempfile
from pathlib import Path

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded
from edit_gallery_film import FPS, Take, probe, run, timecode

NAME = "into-the-living-room"
TITLE = "Into the living room"


def subtitles(take):
    view = take.view
    restored = view("07-restored-flat")
    entrance = take.cue("Open", after=view("05c-three-entrances"))
    stairs = take.cue("MetalStairs")
    closing = take.cue("Close", after=restored)
    if not any(
        event["type"] == "restore" and event["at"] == take.report["bed"]
        for event in take.report["operations"]
    ):
        raise ValueError("Expected the resident to restore beside the bed")
    if not any(event["type"] == "third-flat-reclosed" for event in take.report["operations"]):
        raise ValueError("Expected the third door to close on the return to the street")
    lines = [
        (0, view("03-closed-business") - 12, "Three households live above this shop."),
        (view("03-closed-business"), stairs - 24,
         "With the shop closed, the resident takes the side lane."),
        (stairs, entrance - 12, "The outside stair leads to three private front doors."),
        (entrance, view("06-furnished-flat") - 6,
         "The third door opens onto a reading chair and a woven rug."),
        (view("06-furnished-flat"), view("06b-private-bath") - 15,
         "The bedrooms and kitchen lie farther inside."),
        (view("06b-private-bath") - 6, restored - 9, "A separate door leads to the bath."),
        (restored, closing - 6, "The save reloads beside the bed."),
        (closing, take.count - 9, "The resident shuts the flat and returns to the street."),
    ]
    text = "".join(
        f"{i}\n{timecode(start)} --> {timecode(end)}\n{line}\n\n"
        for i, (start, end, line) in enumerate(lines, 1)
    )
    if any(
        not 0 <= start < end <= take.count or end - start < FPS * 2
        or (i and start < lines[i - 1][1])
        for i, (start, end, _) in enumerate(lines)
    ):
        raise ValueError("Tour timing changed. Review subtitle cues.")
    chapters = [(0, "At the shop"), (stairs, "On the gallery"),
                (entrance, "Inside the third flat"), (restored, "Back to the street")]
    return text, chapters


def video_frames(path):
    # Include timestamps and a SHA-256 of every decoded native video frame.
    return run(["ffmpeg", "-v", "error", "-i", path, "-map", "0:v:0", "-fps_mode", "passthrough",
                "-f", "framehash", "-hash", "sha256", "-"])


def package(directory):
    take = Take(directory, has_hall=False)
    if take.report["version"] != 39 or "05f-gallery-living-room" not in take.views:
        raise ValueError("Expected a v39 direct-gallery living-room walkthrough")
    captions, chapters = subtitles(take)
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        work = Path(tmp)
        srt = work / f"{NAME}.srt"
        srt.write_text(captions, encoding="utf8")
        metadata = work / "chapters.txt"
        stops = [start for start, _ in chapters] + [take.count]
        metadata.write_text(
            f";FFMETADATA1\ntitle={TITLE}\n" + "".join(
                f"[CHAPTER]\nTIMEBASE=1/{FPS}\nSTART={start}\nEND={end}\ntitle={title}\n"
                for (start, title), end in zip(chapters, stops[1:], strict=True)
            ), encoding="utf8",
        )
        film = work / f"{NAME}.mp4"
        run_bounded([
            "ffmpeg", "-v", "error", "-i", take.path, "-i", srt, "-f", "ffmetadata", "-i", metadata,
            "-map", "0:v:0", "-map", "0:a:0", "-map", "1:0", "-map_metadata", "2", "-map_chapters", "2",
            "-c:v", "copy", "-c:a", "aac", "-b:a", "96k", "-c:s", "mov_text",
            "-metadata:s:s:0", "language=eng", "-disposition:s:0", "0", "-movflags", "+faststart", film,
        ], timeout_s=300, check=True)
        video, audio, subs = probe(film)[:3]
        if not (video["codec_name"] == "h264" and video["pix_fmt"] == "yuv420p"
                and video["avg_frame_rate"] == "30/1" and int(video["nb_frames"]) == take.count
                and audio["codec_name"] == "aac" and abs(float(audio["duration"]) - take.count / FPS) < .001
                and subs["codec_name"] == "mov_text" and subs["tags"]["language"] == "eng"
                and not subs["disposition"]["forced"]):
            raise ValueError("Unexpected player streams or channel timing")
        if video_frames(take.path) != video_frames(film):
            raise ValueError("Decoded pictures or video timestamps differ")
        decoded = run(["ffmpeg", "-v", "error", "-i", film, "-map", "0:s:0", "-f", "srt", "-"])
        if decoded.decode("utf-8-sig").replace("\r\n", "\n").strip() != captions.strip():
            raise ValueError("Timed subtitle track differs from the sidecar")
        film.replace(directory / film.name)
        srt.replace(directory / srt.name)
    print(f"{take.count} identical frames, {take.count / FPS:.2f} seconds, "
          f"{len(chapters)} chapters. {directory / film.name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    package(parser.parse_args().directory)
