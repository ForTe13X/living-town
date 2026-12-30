"""Reuse validated fitting partitions. This module also runs in ordinary Python."""

import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

from gauges import HEADER, MAGIC, TRIANGLE, VERTEX
from joinery import FINISHES

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CACHE = ROOT / "local/cache/houdini/town-fittings.cache"
KIT = ROOT / "assets/kits/geometry/town-fittings-v1.bin"


def hython_path(explicit):
    """Prefer the artist's chosen build. Fall back to installed Windows builds."""
    if explicit:
        if not explicit.is_file() or not explicit.stem.lower().startswith("hython"):
            raise SystemExit("--hython must name the Houdini Python executable")
        return explicit.resolve(strict=True)
    if os.getenv("HFS"):
        path = (
            Path(os.environ["HFS"])
            / "bin"
            / ("hython.exe" if os.name == "nt" else "hython")
        )
        if path.is_file():
            return path.resolve()
    found = shutil.which("hython")
    if found:
        return Path(found).resolve()
    if os.name == "nt":
        installs = []
        for base in {os.environ["ProgramFiles"], r"D:\Program Files"}:
            for path in (Path(base) / "Side Effects Software").glob(
                "Houdini */bin/hython.exe"
            ):
                version = path.parents[1].name.removeprefix("Houdini ").split(".")
                if all(c.isdecimal() for c in version):
                    installs.append((tuple(map(int, version)), path))
        if installs:
            return max(installs)[1].resolve()
    raise SystemExit("Select a Houdini installation with --hython PATH or set HFS.")


def run_hython(executable, args):
    # Share the QA launcher's timeout, process ownership and termination rules.
    if os.environ.get("SL_FITTINGS_WORKER"):
        raise SystemExit("Houdini did not start its Python interpreter")
    sys.path.insert(0, str(HERE.parent))
    from pipeline_process import run_command

    work = ROOT / "local" / "tmp"
    work.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=work, prefix="fittings-") as tmp:
        env = {
            **os.environ,
            "TMP": tmp,
            "TEMP": tmp,
            "TMPDIR": tmp,
            "HOUDINI_TEMP_DIR": tmp,
            "PYTHONDONTWRITEBYTECODE": "1",
            "SL_FITTINGS_WORKER": "1",
        }
        env.setdefault("HOUDINI_MAXTHREADS", "8")
        try:
            result = run_command(
                [str(executable), str(HERE / "workshop.py"), *args],
                timeout=600,
                env=env,
            )
        except subprocess.TimeoutExpired as exc:
            raise SystemExit("Houdini exceeded the 10 minute cook limit") from exc
        print(result.stdout, end="")
        print(result.stderr, end="", file=sys.stderr)
        if result.returncode:
            raise SystemExit(result.returncode)


def replace_if_changed(path, data):
    if path.is_file() and path.read_bytes() == data:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        pending = Path(f.name)
    try:
        pending.write_bytes(data)
        os.replace(pending, path)
    finally:
        pending.unlink(missing_ok=True)


def recipe_keys(drawings, executable):
    """Stock, contacts, animation and sockets all belong to the same fitting."""
    build = executable.stat()
    shared = hashlib.sha256()
    shared.update(
        json.dumps(
            [str(executable), build.st_size, build.st_mtime_ns, list(FINISHES.items())]
        ).encode()
    )
    # A change to an authoring function is captured in its resulting drawing.
    # A change to a common operator, packer or gauge affects every drawing.
    for source in ("workshop.py", "batch.py", "joinery.py", "gauges.py"):
        shared.update((HERE / source).read_text(encoding="utf-8").encode())
    keys = {}
    for drawing in drawings:
        if drawing.name in keys:
            raise ValueError(f"Duplicate fitting {drawing.name}")
        digest = shared.copy()
        digest.update(
            json.dumps(drawing, default=vars, sort_keys=True, allow_nan=False).encode()
        )
        keys[drawing.name] = digest.hexdigest()
    return keys


def pack_parts(parts):
    payload = bytearray()
    header = {"finishes": list(FINISHES.items()), "models": []}
    for model, geometry in parts:
        header["models"].append(model)
        payload.extend(geometry)
    encoded = json.dumps(header, separators=(",", ":")).encode("utf-8")
    return HEADER.pack(MAGIC, len(encoded)) + encoded + payload


def unpack_parts(kit):
    if len(kit) < HEADER.size:
        raise ValueError("Missing fitting header")
    magic, size = HEADER.unpack_from(kit)
    offset = HEADER.size + size
    header = json.loads(kit[HEADER.size : offset])
    if magic != MAGIC or header["finishes"] != [[k, v] for k, v in FINISHES.items()]:
        raise ValueError("Unexpected fitting format")
    parts = {}
    for info in header["models"]:
        name = info["name"]
        end = (
            offset + info["vertices"] * VERTEX.size + info["triangles"] * TRIANGLE.size
        )
        if name in parts or not offset < end <= len(kit):
            raise ValueError(f"Invalid or duplicate fitting {name}")
        parts[name] = info, kit[offset:end]
        offset = end
    if offset != len(kit):
        raise ValueError("Trailing fitting data")
    return parts


def reuse_others(out, keys, selected):
    """Start a focused edit from the current draft, or the shipped library."""
    selected = set(selected)
    unknown = selected.difference(keys)
    if unknown:
        raise ValueError(f"Unknown fittings {', '.join(sorted(unknown))}")
    source = out if out.exists() else KIT
    parts = unpack_parts(source.read_bytes())
    if list(parts) != list(keys):
        raise ValueError(f"{source} has a different fitting list or order")
    return {name: part for name, part in parts.items() if name not in selected}


def cache_bytes(keys, kit):
    # One atomic, bounded entry instead of one file per recipe revision.
    payload = json.dumps(keys).encode() + b"\n" + kit
    return hashlib.sha256(payload).digest() + payload


def read_cache(path, keys):
    """Return the exact prior kit on a hit, or only its compatible pieces."""
    try:
        if not path.is_file() or path.stat().st_size > 64 * 1024 * 1024:
            return None, {}
        raw = path.read_bytes()
        signature, payload = raw[:32], raw[32:]
        if hashlib.sha256(payload).digest() != signature:
            return None, {}
        line, kit = payload.split(b"\n", 1)
        prior = json.loads(line)
        parts = unpack_parts(kit)
        if list(prior) != list(parts):
            return None, {}
        if list(prior.items()) == list(keys.items()):
            return kit, {}
        return None, {
            name: part
            for name, part in parts.items()
            if name in keys and prior[name] == keys[name]
        }
    except (OSError, ValueError, TypeError, KeyError, AttributeError, struct.error):
        return None, {}
