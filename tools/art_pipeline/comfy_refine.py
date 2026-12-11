"""Run an installed ComfyUI x2 upscaler on an original texture and compare to bicubic.

Install requests and Pillow locally. Start or forward your ComfyUI API before
running this tool. The report excludes the endpoint, local paths and prompt ID.
"""

import argparse
import hashlib
import io
import json
import math
import time
import uuid
from pathlib import Path
from urllib.parse import urlparse

import requests
from PIL import Image, ImageChops, ImageDraw, ImageOps, ImageStat


def sha(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def score(reference, image):
    if reference.size != image.size:
        raise ValueError("Restored and reference image sizes differ")
    err = ImageStat.Stat(ImageChops.difference(reference, image))
    rmse = math.sqrt(sum(v * v for v in err.rms) / 3)
    return {
        "rgb_rmse_0_255": rmse,
        "rgb_psnr_db": 20 * math.log10(255 / rmse) if rmse else None,
        "rgb_mean_absolute_error_0_255": sum(err.mean) / 3,
    }


def graph(upload_name, model, output_name):
    workflow = json.loads(Path(__file__).with_name("comfy_x2_api.json").read_text())
    workflow["1"]["inputs"]["image"] = upload_name
    workflow["2"]["inputs"]["model_name"] = model
    workflow["4"]["inputs"]["filename_prefix"] = output_name
    return workflow


def compare_preview(reference, bicubic, refined, directory, long_edge):
    """Compare low-pass filtered colour at a common footprint, and show native detail."""
    scale = min(1, long_edge / max(reference.size))
    size = tuple(max(1, round(side * scale)) for side in reference.size)
    originals = (reference, bicubic, refined)
    previews = [im.resize(size, Image.Resampling.LANCZOS) for im in originals]

    gutter, heading = 12, 24
    col = max(134, size[0])
    crop_w, crop_h = min(col, reference.width), min(96, reference.height)
    left, top = (reference.width - crop_w) // 2, (reference.height - crop_h) // 2
    crop_box = (left, top, left + crop_w, top + crop_h)
    crop_label_y = gutter + heading + size[1] + gutter
    plate_size = (3 * col + 4 * gutter, crop_label_y + heading + crop_h + gutter)
    plate = Image.new("RGB", plate_size, "#202423")
    draw = ImageDraw.Draw(plate)
    for index, label in enumerate(("Reference", "Bicubic x2", "Neural x2")):
        x = gutter + index * (col + gutter)
        draw.text((x, gutter), label, fill="white")
        plate.paste(previews[index], (x, gutter + heading))
        draw.text((x, crop_label_y), "Center detail, 1:1", fill="#c6c9c7")
        plate.paste(originals[index].crop(crop_box), (x, crop_label_y + heading))
    plate.save(directory / "comparison.png")
    return {
        "size": size,
        "filter": "Lanczos",
        "bicubic": score(previews[0], previews[1]),
        "neural_x2": score(previews[0], previews[2]),
    }


def run(source, directory, api, model, max_width, deadline, preview_side=192):
    api = api.rstrip("/")
    directory.mkdir(parents=True, exist_ok=True)
    source_sha = sha(source)
    with Image.open(source) as src:
        if "A" in src.getbands() and src.getchannel("A").getextrema()[0] != 255:
            raise ValueError("Use an opaque original color/material face")
        original = ImageOps.exif_transpose(src).convert("RGB")
    factor = min(1, max_width / max(original.size))
    target = tuple(max(2, round(x * factor / 2) * 2) for x in original.size)
    reference = original.resize(target, Image.Resampling.LANCZOS)
    lower = reference.resize(tuple(x // 2 for x in target), Image.Resampling.LANCZOS)
    bicubic = lower.resize(target, Image.Resampling.BICUBIC)
    reference.save(directory / "reference.png")
    lower.save(directory / "input_half.png")
    bicubic.save(directory / "bicubic.png")
    with requests.Session() as client:
        if urlparse(api).hostname in {"localhost", "127.0.0.1", "::1"}:
            client.trust_env = False

        def get(endpoint, **kw):
            resp = client.get(f"{api}/{endpoint}", timeout=20, **kw)
            resp.raise_for_status()
            return resp

        system = get("system_stats").json()
        nodes = get("object_info").json()
        template = graph("input.png", model, "research")
        missing = {v["class_type"] for v in template.values()} - nodes.keys()
        if missing:
            raise RuntimeError(f"Unavailable nodes: {sorted(missing)}")
        if model not in get("models/upscale_models").json():
            raise RuntimeError(
                f"Upscaler is absent on the specified ComfyUI service: {model}"
            )
        if get("prompt").json()["exec_info"]["queue_remaining"]:
            raise RuntimeError(
                "This service has queued work; use the experiment's idle instance"
            )
        client_id = uuid.uuid4().hex
        with (directory / "input_half.png").open("rb") as data:
            uploaded = client.post(
                f"{api}/upload/image",
                files={"image": (f"refine-{client_id}.png", data, "image/png")},
                timeout=30,
            )
            uploaded.raise_for_status()
        filename = uploaded.json()["name"]
        prompt = graph(filename, model, "refine-" + client_id)
        started = time.monotonic()
        queued = client.post(
            f"{api}/prompt", json={"prompt": prompt, "client_id": client_id}, timeout=20
        )
        queued.raise_for_status()
        job = queued.json()["prompt_id"]
        while True:
            history = get("history/" + job).json().get(job)
            if history:
                if history["status"].get("status_str") != "success":
                    kinds = [
                        (d.get("node_type"), d.get("exception_type"))
                        for t, d in history["status"].get("messages", [])
                        if t == "execution_error"
                    ]
                    raise RuntimeError(f"Inference failed: {kinds}")
                image = history["outputs"]["4"]["images"][0]
                break
            if time.monotonic() - started > deadline:
                raise TimeoutError("Own prompt exceeded the time budget")
            time.sleep(0.35)
        elapsed = time.monotonic() - started
        with Image.open(io.BytesIO(get("view", params=image).content)) as out:
            result = out.convert("RGB")
    if result.size != reference.size:
        raise ValueError(
            f"Expected a 2x model, received {result.size} for input {lower.size}"
        )
    result.save(directory / "refined.png")
    receipt = {
        "input_sha256": source_sha,
        "original_size": original.size,
        "inference_size": lower.size,
        "target_size": target,
        "model_filename": model,
        "graph": template,
        "service_version": system["system"].get("comfyui_version"),
        "torch": system["system"].get("pytorch_version"),
        "devices": [
            {"name": d["name"], "vram_total_bytes": d["vram_total"]}
            for d in system["devices"]
        ],
        "queue_to_observed_completion_seconds": round(elapsed, 3),
        "bicubic": score(reference, bicubic),
        "neural_x2": score(reference, result),
        "preview": compare_preview(reference, bicubic, result, directory, preview_side),
        "file_sha256": {
            name: sha(directory / name)
            for name in (
                "reference.png",
                "input_half.png",
                "bicubic.png",
                "refined.png",
            )
        },
    }
    (directory / "receipt.json").write_text(
        json.dumps(receipt, indent=2) + "\n", encoding="utf-8"
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("input", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--api", default="http://127.0.0.1:8188")
    p.add_argument("--model", default="RealESRGAN_x2plus.pth")
    p.add_argument("--max-reference-side", type=int, default=1024)
    p.add_argument(
        "--preview-side", type=int, default=192,
        help="Long edge of the reduced comparison in pixels",
    )
    p.add_argument("--deadline", type=float, default=180)
    a = p.parse_args()
    if a.max_reference_side < 2 or a.deadline <= 0 or a.preview_side < 1:
        p.error("Reference size must be at least two, preview size and deadline positive")
    run(a.input, a.output, a.api, a.model, a.max_reference_side, a.deadline, a.preview_side)


if __name__ == "__main__":
    main()
