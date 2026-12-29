"""Pure-Python & art_baker-backed KTX2 reader/writer with Zstd supercompression."""

from __future__ import annotations

from dataclasses import dataclass
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
from typing import Sequence

import numpy as np
import zstandard

TOOLS_ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = TOOLS_ROOT.parent
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))

from common.proc_guard import run_bounded

KTX2_IDENTIFIER = b"\xABKTX 20\xBB\r\n\x1A\n"
VK_FORMAT_R8G8B8A8_UNORM = 37
VK_FORMAT_R8G8B8A8_SRGB = 43
VK_FORMAT_BC5_UNORM_BLOCK = 141
VK_FORMAT_BC7_UNORM_BLOCK = 145
VK_FORMAT_BC7_SRGB_BLOCK = 146
SUPERCOMPRESSION_NONE = 0
SUPERCOMPRESSION_ZSTD = 2

BC_FORMATS = (
    VK_FORMAT_BC5_UNORM_BLOCK,
    VK_FORMAT_BC7_UNORM_BLOCK,
    VK_FORMAT_BC7_SRGB_BLOCK,
)


def _cargo_env() -> dict[str, str]:
    env = os.environ.copy()
    cargo_bin = Path.home() / ".cargo" / "bin"
    if cargo_bin.is_dir():
        path = env.get("PATH", "")
        if str(cargo_bin) not in path:
            env["PATH"] = f"{cargo_bin}{os.pathsep}{path}"
    return env


def ensure_art_baker() -> Path:
    exe_name = "art_baker.exe" if os.name == "nt" else "art_baker"
    env_bin = os.environ.get("ART_BAKER_BIN")
    if env_bin:
        cand = Path(env_bin)
        if cand.is_file():
            return cand
    search_roots = [REPO_ROOT]
    # Support git worktrees located under <main_repo>/.worktrees/<name>
    if REPO_ROOT.parent.name == ".worktrees":
        search_roots.append(REPO_ROOT.parents[1])
    for root in search_roots:
        for profile in ("release", "debug"):
            candidate = root / "target" / profile / exe_name
            if candidate.is_file():
                return candidate
    candidate = REPO_ROOT / "target" / "release" / exe_name
    run_bounded(
        ["cargo", "build", "--release", "--locked", "-p", "art_baker"],
        cwd=REPO_ROOT,
        env=_cargo_env(),
        timeout_s=300.0,
        check=True,
    )
    if not candidate.is_file():
        raise FileNotFoundError(f"art_baker binary not found at {candidate}")
    return candidate


@dataclass
class Ktx2Image:
    vk_format: int
    type_size: int
    width: int
    height: int
    depth: int
    layer_count: int
    face_count: int
    supercompression: int
    dfd: bytes
    kvd: bytes
    sgd: bytes
    levels_raw: list[bytes]

    @property
    def level_count(self) -> int:
        return len(self.levels_raw)

    @property
    def is_rgba8(self) -> bool:
        return self.vk_format in (VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R8G8B8A8_SRGB)

    @property
    def is_bc(self) -> bool:
        return self.vk_format in BC_FORMATS

    def uncompressed_gpu_bytes(self) -> int:
        return sum(len(lvl) for lvl in self.levels_raw)

    def level_arrays(self) -> list[np.ndarray]:
        if not self.is_rgba8:
            raise ValueError(f"Unsupported vkFormat {self.vk_format} for direct RGBA8 decoding")
        arrays: list[np.ndarray] = []
        for level, raw in enumerate(self.levels_raw):
            mw = max(1, self.width >> level)
            mh = max(1, self.height >> level)
            expected = mw * mh * 4
            if len(raw) != expected:
                raise ValueError(
                    f"Mip {level} size {len(raw)} differs from expected {expected} ({mw}x{mh}x4)"
                )
            arrays.append(np.frombuffer(raw, dtype=np.uint8).reshape(mh, mw, 4).copy())
        return arrays


def read_ktx2(path: Path) -> Ktx2Image:
    data = path.read_bytes()
    if len(data) < 80 or data[:12] != KTX2_IDENTIFIER:
        raise ValueError(f"{path}: invalid KTX2 identifier")
    (
        vk_format,
        type_size,
        width,
        height,
        depth,
        layer_count,
        face_count,
        level_count,
        supercompression,
        dfd_offset,
        dfd_length,
        kvd_offset,
        kvd_length,
        sgd_offset,
        sgd_length,
    ) = struct.unpack_from("<13I2Q", data, 12)
    if level_count < 1:
        raise ValueError(f"{path}: invalid KTX2 levelCount {level_count}")
    if supercompression not in (SUPERCOMPRESSION_NONE, SUPERCOMPRESSION_ZSTD):
        raise ValueError(f"{path}: unsupported supercompressionScheme {supercompression}")
    index_end = 80 + 24 * level_count
    if index_end > len(data):
        raise ValueError(f"{path}: truncated KTX2 level index")
    dfd = data[dfd_offset : dfd_offset + dfd_length] if dfd_length else b""
    kvd = data[kvd_offset : kvd_offset + kvd_length] if kvd_length else b""
    sgd = data[sgd_offset : sgd_offset + sgd_length] if sgd_length else b""

    decompressor = zstandard.ZstdDecompressor() if supercompression == SUPERCOMPRESSION_ZSTD else None
    levels_raw: list[bytes] = []
    for level in range(level_count):
        byte_offset, byte_length, uncompressed_length = struct.unpack_from("<3Q", data, 80 + 24 * level)
        if byte_offset + byte_length > len(data):
            raise ValueError(f"{path}: mip {level} exceeds file length")
        chunk = data[byte_offset : byte_offset + byte_length]
        if decompressor is not None:
            raw = decompressor.decompress(chunk, max_output_size=max(uncompressed_length, 1))
        else:
            raw = chunk
        if len(raw) != uncompressed_length:
            raise ValueError(
                f"{path}: mip {level} decoded {len(raw)} bytes, expected {uncompressed_length}"
            )
        levels_raw.append(raw)

    return Ktx2Image(
        vk_format=vk_format,
        type_size=type_size,
        width=width,
        height=height,
        depth=depth,
        layer_count=layer_count,
        face_count=face_count,
        supercompression=supercompression,
        dfd=dfd,
        kvd=kvd,
        sgd=sgd,
        levels_raw=levels_raw,
    )


def rgba8_descriptor(srgb: bool) -> bytes:
    header = struct.pack(
        "<IIHH4B4B8B",
        92,
        0,
        2,
        88,
        1,
        1,
        2 if srgb else 1,
        0,
        0,
        0,
        0,
        0,
        4,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    )
    return header + b"".join(
        struct.pack("<HBB4BII", 8 * i, 7, channel, 0, 0, 0, 0, 0, 255)
        for i, channel in enumerate((0, 1, 2, 15 | (0x10 if srgb else 0)))
    )


def default_kvd(writer: bytes = b"Survival Lab pure-Python KTX2 writer") -> bytes:
    value = b"KTXwriter\0" + writer + b"\0"
    return struct.pack("<I", len(value)) + value + bytes((-len(value)) % 4)


def write_ktx2(
    path: Path,
    levels: Sequence[np.ndarray],
    srgb: bool,
    *,
    writer: bytes = b"Survival Lab pure-Python KTX2 writer",
    zstd_level: int = 12,
) -> None:
    if not levels:
        raise ValueError("KTX2 requires at least one mip level")
    height, width = levels[0].shape[:2]
    dfd = rgba8_descriptor(srgb)
    kvd = default_kvd(writer)
    image = Ktx2Image(
        vk_format=VK_FORMAT_R8G8B8A8_SRGB if srgb else VK_FORMAT_R8G8B8A8_UNORM,
        type_size=1,
        width=width,
        height=height,
        depth=0,
        layer_count=0,
        face_count=1,
        supercompression=SUPERCOMPRESSION_ZSTD,
        dfd=dfd,
        kvd=kvd,
        sgd=b"",
        levels_raw=[np.ascontiguousarray(level, dtype=np.uint8).tobytes() for level in levels],
    )
    write_ktx2_image(path, image, zstd_level=zstd_level)


def write_ktx2_image(path: Path, image: Ktx2Image, *, zstd_level: int = 12) -> None:
    level_count = image.level_count
    dfd_offset = 80 + 24 * level_count if image.dfd else 0
    kvd_offset = (80 + 24 * level_count + len(image.dfd)) if image.kvd else 0
    kvd = image.kvd + bytes((-len(image.kvd)) % 4)
    offset = 80 + 24 * level_count + len(image.dfd) + len(kvd)
    sgd_offset = offset if image.sgd else 0
    offset += len(image.sgd)

    compressor = (
        zstandard.ZstdCompressor(level=zstd_level)
        if image.supercompression == SUPERCOMPRESSION_ZSTD
        else None
    )
    index: list[bytes | None] = [None] * level_count
    payload: list[bytes] = []
    for level in reversed(range(level_count)):
        raw = image.levels_raw[level]
        compressed = compressor.compress(raw) if compressor is not None else raw
        index[level] = struct.pack("<3Q", offset, len(compressed), len(raw))
        payload.append(compressed)
        offset += len(compressed)

    header = struct.pack(
        "<13I2Q",
        image.vk_format,
        image.type_size,
        image.width,
        image.height,
        image.depth,
        image.layer_count,
        image.face_count,
        level_count,
        image.supercompression,
        dfd_offset,
        len(image.dfd),
        kvd_offset,
        len(kvd),
        sgd_offset,
        len(image.sgd),
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"".join([KTX2_IDENTIFIER, header, *index, image.dfd, kvd, image.sgd, *payload])
    )


def supercompress_ktx2_zstd(path: Path, *, zstd_level: int = 9) -> None:
    image = read_ktx2(path)
    if image.supercompression == SUPERCOMPRESSION_ZSTD:
        return
    image.supercompression = SUPERCOMPRESSION_ZSTD
    write_ktx2_image(path, image, zstd_level=zstd_level)


def queue_triplet(
    jobs: list[dict],
    out_dir: Path,
    stem: str,
    levels: dict[str, list[np.ndarray]],
    *,
    writer: str,
    fast: bool = False,
    normal_suffix: str = "nor_gl",
) -> None:
    """Queue the colour, tangent-space normal and packed material together."""
    for name, fmt in (
        ("Diffuse", "bc7-srgb"), (normal_suffix, "bc5-unorm"), ("arm", "bc7-unorm")
    ):
        jobs.append({
            "format": fmt,
            "levels": levels[name],
            "output": out_dir / f"{stem}-{name}.ktx2",
            "preserve_alpha": name == "Diffuse",
            "fast": fast,
            "writer": writer,
        })


def batch_encode_raw_mips(
    jobs: Sequence[dict],
    *,
    zstd_level: int = 9,
) -> None:
    """Batch-encode precomputed RGBA8 mip chains to BC7/BC5 KTX2 via art_baker + Zstd.

    Each item in `jobs` is:
      {
        "format": "bc7-srgb" | "bc7-unorm" | "bc5-unorm",
        "levels": [np.ndarray (H,W,4) uint8, ...],
        "output": Path,
        "preserve_alpha": bool (default True),
        "fast": bool (default False),
        "writer": str (optional),
      }
    """
    if not jobs:
        return
    baker = ensure_art_baker()
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        manifest_jobs = []
        outputs: list[Path] = []
        for idx, job in enumerate(jobs):
            levels = job["levels"]
            h, w = levels[0].shape[:2]
            raw_path = tmp_dir / f"job_{idx}.raw"
            with raw_path.open("wb") as fh:
                for lvl in levels:
                    arr = np.ascontiguousarray(lvl, dtype=np.uint8)
                    if arr.ndim == 2:
                        arr = np.repeat(arr[..., None], 4, axis=2)
                    elif arr.shape[2] == 3:
                        alpha = np.full((*arr.shape[:2], 1), 255, dtype=np.uint8)
                        arr = np.concatenate((arr, alpha), axis=2)
                    fh.write(arr.tobytes())
            out_path = Path(job["output"])
            outputs.append(out_path)
            manifest_jobs.append(
                {
                    "format": job["format"],
                    "width": int(w),
                    "height": int(h),
                    "raw_mips_path": str(raw_path),
                    "output_ktx2": str(out_path),
                    "preserve_alpha": bool(job.get("preserve_alpha", True)),
                    "fast": bool(job.get("fast", False)),
                    "writer": job.get("writer", "Survival Lab art_baker"),
                }
            )
        manifest_path = tmp_dir / "raw_mips_manifest.json"
        manifest_path.write_text(json.dumps({"jobs": manifest_jobs}), encoding="utf-8")
        run_bounded(
            [str(baker), "raw-mips", "--manifest", str(manifest_path)],
            timeout_s=300.0,
            check=True,
        )
    for out_path in outputs:
        supercompress_ktx2_zstd(out_path, zstd_level=zstd_level)


def decode_ktx2_mip0_map(paths: Sequence[Path]) -> dict[Path, np.ndarray]:
    """Decode mip 0 of multiple KTX2 files (RGBA8 directly, BC5/BC7 via art_baker)."""
    result: dict[Path, np.ndarray] = {}
    bc_paths: list[Path] = []
    for path in paths:
        img = read_ktx2(path)
        if img.is_rgba8:
            result[path] = img.level_arrays()[0]
        elif img.is_bc:
            bc_paths.append(path)
        else:
            raise ValueError(f"{path}: unsupported vkFormat {img.vk_format}")

    if bc_paths:
        baker = ensure_art_baker()
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            jobs = []
            raw_files: list[tuple[Path, Path]] = []
            for idx, p in enumerate(bc_paths):
                raw_out = tmp_dir / f"dec_{idx}.raw"
                jobs.append({"input_ktx2": str(p), "output_raw": str(raw_out), "level": 0})
                raw_files.append((p, raw_out))
            manifest = tmp_dir / "decode_manifest.json"
            meta_out = tmp_dir / "meta.json"
            manifest.write_text(json.dumps({"jobs": jobs}), encoding="utf-8")
            run_bounded(
                [
                    str(baker),
                    "decode-ktx2-batch",
                    "--manifest",
                    str(manifest),
                    "--meta-out",
                    str(meta_out),
                ],
                timeout_s=300.0,
                check=True,
            )
            meta = json.loads(meta_out.read_text(encoding="utf-8"))
            for p, raw_out in raw_files:
                info = meta[str(p)]
                w, h = int(info["width"]), int(info["height"])
                arr = np.frombuffer(raw_out.read_bytes(), dtype=np.uint8).reshape(h, w, 4).copy()
                result[p] = arr
    return result


def flip_ktx2_green(path: Path, *, zstd_level: int = 12) -> None:
    """Invert the green (Y) channel across every mip level of an RGBA8 KTX2 normal map."""
    image = read_ktx2(path)
    arrays = image.level_arrays()
    updated: list[bytes] = []
    for arr in arrays:
        arr[..., 1] = 255 - arr[..., 1]
        updated.append(arr.tobytes())
    image.levels_raw = updated
    write_ktx2_image(path, image, zstd_level=zstd_level)
