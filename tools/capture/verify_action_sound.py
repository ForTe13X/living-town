"""Decode a native sandbox movie and verify its audio against the game mixer."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import sys

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import BoundedProcess, run_bounded


def verify(movie, log):
    text = log.read_text(encoding="utf-8")
    mix = re.search(r"Game sound: (\d+) actions, (\d+) samples, PCM FNV-1a ([0-9a-f]{16})\.", text)
    record = re.search(r"Recorded (\d+) native frames at (\d+) fps", text)
    if not mix or not record:
        raise ValueError("The engine log has no completed picture and sound capture.")
    metadata = json.loads(run_bounded([
        "ffprobe", "-v", "error", "-count_frames", "-show_streams", "-of", "json", str(movie)
    ], timeout_s=60, capture_output=True, check=True).stdout)
    video, = (s for s in metadata["streams"] if s["codec_type"] == "video")
    audio, = (s for s in metadata["streams"] if s["codec_type"] == "audio")
    frames = int(video["nb_read_frames"])
    rate = int(audio["sample_rate"])
    if (frames, audio["codec_name"], audio["channels"]) != (int(record[1]), "alac", 1):
        raise ValueError("Unexpected decoded frame count or audio format.")
    if rate != 24000 or frames * rate != int(mix[2]) * int(record[2]):
        raise ValueError("The game picture and sound durations differ.")
    sha = hashlib.sha256()
    fnv = 0xcbf29ce484222325
    samples = active = peak = 0
    with BoundedProcess([
        "ffmpeg", "-nostdin", "-v", "error", "-xerror", "-i", str(movie),
        "-map", "0:a:0", "-f", "s16le", "-c:a", "pcm_s16le", "pipe:1"
    ], timeout_s=300, stdout=subprocess.PIPE) as child:
        while block := child.stdout.read(65536):
            sha.update(block)
            for byte in block:
                fnv = ((fnv ^ byte) * 0x100000001b3) & 0xffffffffffffffff
            for (sample,) in struct.iter_unpack("<h", block):
                samples += 1
                active += sample != 0
                peak = max(peak, abs(sample))
        if child.wait():
            raise ValueError("FFmpeg failed to decode the audio.")
    if samples != int(mix[2]) or f"{fnv:016x}" != mix[3] or not active:
        raise ValueError("Decoded PCM differs from the mix produced during gameplay.")
    return {"frames": frames, "fps": int(record[2]), "actions": int(mix[1]),
            "channels": 1, "sample_rate": rate, "samples": samples,
            "nonzero_samples": active, "peak_i16": peak, "fnv1a64": mix[3],
            "pcm_sha256": sha.hexdigest(), "movie": movie.name}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("movie", type=Path)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    print(json.dumps(verify(args.movie, args.log), indent=2))
