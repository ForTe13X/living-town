"""Reconstruct a vertex-coloured mesh from a foreground-isolated RGBA image with TripoSR.

Use the official TripoSR checkout at 107cefdc244c39106fa830359024f6a2f1c78871
and its published config/model. The learned triplane and density/colour queries
run in upstream PyTorch. Scikit-image extracts the isosurface on CPU when the
native torchmcubes extension is unavailable.
"""

import argparse
import hashlib
import importlib.util
import json
import sys
import time
import types
from pathlib import Path

MODEL_SHA = "429e2c6b22a0923967459de24d67f05962b235f79cde6b032aa7ed2ffcd970ee"


def hash_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(8 * 1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def cpu_surface_adapter():
    """Return vertex coordinates in the z,y,x convention expected by torchmcubes."""
    import numpy as np
    import torch
    from skimage.measure import marching_cubes

    def surface(level, threshold):
        vertices, faces, _, _ = marching_cubes(
            level.detach().float().cpu().numpy(),
            float(threshold),
            allow_degenerate=False,
        )
        # The official helper converts the extension's z,y,x back to x,y,z.
        # skimage already returns axes in index order, so adapt exactly once.
        return torch.from_numpy(vertices[:, [2, 1, 0]].copy()), torch.from_numpy(
            np.asarray(faces, dtype=np.int64).copy()
        )

    adapter = types.ModuleType("torchmcubes")
    adapter.marching_cubes = surface
    sys.modules["torchmcubes"] = adapter


def reconstruct(a):
    import numpy as np
    import torch
    from omegaconf import OmegaConf
    from PIL import Image

    if not torch.cuda.is_available():
        raise RuntimeError("This experiment requires CUDA")
    if hash_file(a.weights / "model.ckpt") != MODEL_SHA:
        raise ValueError("Unexpected TripoSR checkpoint digest")
    sys.path.insert(0, str(a.upstream.resolve()))
    if importlib.util.find_spec("torchmcubes") is None:
        cpu_surface_adapter()
        extractor = "scikit-image Lewiner marching cubes (CPU)"
    else:
        extractor = "upstream torchmcubes"
    from tsr.system import TSR
    from tsr.utils import resize_foreground

    with Image.open(a.input) as source:
        if "A" not in source.getbands():
            raise ValueError("A foreground-isolated RGBA render is required")
        rgba = source.convert("RGBA")
        if rgba.getchannel("A").getextrema() != (0, 255):
            raise ValueError("Expected transparent background and an opaque prop")
        image = (
            np.asarray(resize_foreground(rgba, a.foreground_ratio), dtype=np.float32)
            / 255
        )
        rgb = Image.fromarray(
            np.uint8(
                np.clip(
                    image[:, :, :3] * image[:, :, 3:] + 0.5 * (1 - image[:, :, 3:]),
                    0,
                    1,
                )
                * 255
            )
        )
    a.output.mkdir(parents=True, exist_ok=True)
    rgb.save(a.output / "condition.png")
    start = time.monotonic()
    cfg = OmegaConf.load(a.weights / "config.yaml")
    OmegaConf.resolve(cfg)
    model = TSR(cfg)
    model.load_state_dict(
        torch.load(a.weights / "model.ckpt", map_location="cpu", weights_only=True)
    )
    model = model.eval().cuda()
    model.renderer.set_chunk_size(a.chunk)
    torch.cuda.synchronize()
    loaded = time.monotonic()
    torch.cuda.reset_peak_memory_stats()
    with torch.inference_mode():
        code = model([rgb], device="cuda:0")
        torch.cuda.synchronize()
        encoded = time.monotonic()
        (mesh,) = model.extract_mesh(
            code, True, resolution=a.resolution, threshold=a.threshold
        )
        torch.cuda.synchronize()
    finished = time.monotonic()
    if mesh.volume < 0:
        mesh.invert()
    mesh.export(a.output / "reconstructed.ply")
    mesh.export(a.output / "reconstructed.glb")
    info = {
        "input_sha256": hash_file(a.input),
        "checkpoint_sha256": MODEL_SHA,
        "foreground_ratio": a.foreground_ratio,
        "resolution": a.resolution,
        "density_threshold": a.threshold,
        "query_chunk": a.chunk,
        "extractor": extractor,
        "hardware": torch.cuda.get_device_name(),
        "torch": str(torch.__version__),
        "cuda": str(torch.version.cuda),
        "load_seconds": round(loaded - start, 3),
        "encode_seconds": round(encoded - loaded, 3),
        "mesh_seconds": round(finished - encoded, 3),
        "peak_allocated_gpu_bytes_after_load": torch.cuda.max_memory_allocated(),
        "vertices": len(mesh.vertices),
        "triangles": len(mesh.faces),
        "watertight": bool(mesh.is_watertight),
        "components": len(mesh.split(only_watertight=False)),
        "euler_number": int(mesh.euler_number),
        "surface_bounds": mesh.bounds.tolist(),
        "visuals": mesh.visual.kind,
        "objects": {
            f: hash_file(a.output / f)
            for f in ("condition.png", "reconstructed.ply", "reconstructed.glb")
        },
    }
    (a.output / "receipt.json").write_text(
        json.dumps(info, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--upstream", type=Path, required=True)
    parser.add_argument("--weights", type=Path, required=True)
    parser.add_argument("--resolution", type=int, default=128)
    parser.add_argument("--threshold", type=float, default=25.0)
    parser.add_argument("--chunk", type=int, default=8192)
    parser.add_argument("--foreground-ratio", type=float, default=0.85)
    args = parser.parse_args()
    if not 0 < args.foreground_ratio <= 1 or args.resolution < 16 or args.chunk <= 0:
        parser.error("Invalid grid, chunk or foreground ratio")
    reconstruct(args)
