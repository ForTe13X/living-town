#!/usr/bin/env python3
"""Survival Lab Consolidated High-Performance Workflow Pipeline (P28, stdlib only).

Unifies asset baking/validation, multi-tier verification, release roofline benchmarking,
native RTX/DX12/Vulkan capture auditing, unified JSON/HTML QA scorecards, and workspace
hygiene under a single Windows PowerShell 5.1 & cross-platform safe CLI.

Subcommands:
  bake      Incremental BLAKE3 manifest check + art_baker tests/ontology + 9-dim UE Fab audit.
  verify    Auto-routed E:\\Dev target/tmp + 16C/32T parallel scaling + fmt/clippy + Tier 0/1/2.
  bench     Release polyglot/SIMD/TN/TimingWheel benchmarks validated against regression floors.
  capture   Native sandbox.exe Plate B/courtyard 30 fps AVX-512VBMI MP4 + ffprobe/0-black audit.
  qa        Execute Tiers 0..N and emit unified qa_report.json + standalone qa_scorecard.html.
  cleanup   Reap abandoned capture/cache writes and report disk usage. User caches are opt-in.

Global flags:
  --dry-run / --plan-only   Emit exact execution plan without running subprocesses or deleting files.
  --self-test               Verify CLI parsing, BLAKE3 hashing, metrics, and JSON/HTML reports (<1s).
"""

from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass, field
import datetime
import html
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from typing import Any


# ---------------------------------------------------------------------------
# Pure-Python stdlib BLAKE3 (official specification, zero third-party deps)
# ---------------------------------------------------------------------------

_BLAKE3_OUT_LEN = 32
_BLAKE3_BLOCK_LEN = 64
_BLAKE3_CHUNK_LEN = 1024

_BLAKE3_CHUNK_START = 1 << 0
_BLAKE3_CHUNK_END = 1 << 1
_BLAKE3_PARENT = 1 << 2
_BLAKE3_ROOT = 1 << 3

_BLAKE3_IV = (
    0x6A09E667,
    0xBB67AE85,
    0x3C6EF372,
    0xA54FF53A,
    0x510E527F,
    0x9B05688C,
    0x1F83D9AB,
    0x5BE0CD19,
)

_BLAKE3_MSG_PERM = (2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8)
_MASK32 = 0xFFFFFFFF


def _rotr32(x: int, n: int) -> int:
    return ((x >> n) | ((x << (32 - n)) & _MASK32)) & _MASK32


def _blake3_g(state: list[int], a: int, b: int, c: int, d: int, mx: int, my: int) -> None:
    sa = (state[a] + state[b] + mx) & _MASK32
    sd = _rotr32(state[d] ^ sa, 16)
    sc = (state[c] + sd) & _MASK32
    sb = _rotr32(state[b] ^ sc, 12)
    sa = (sa + sb + my) & _MASK32
    sd = _rotr32(sd ^ sa, 8)
    sc = (sc + sd) & _MASK32
    sb = _rotr32(sb ^ sc, 7)
    state[a], state[b], state[c], state[d] = sa, sb, sc, sd


def _blake3_round(state: list[int], m: list[int]) -> None:
    _blake3_g(state, 0, 4, 8, 12, m[0], m[1])
    _blake3_g(state, 1, 5, 9, 13, m[2], m[3])
    _blake3_g(state, 2, 6, 10, 14, m[4], m[5])
    _blake3_g(state, 3, 7, 11, 15, m[6], m[7])
    _blake3_g(state, 0, 5, 10, 15, m[8], m[9])
    _blake3_g(state, 1, 6, 11, 12, m[10], m[11])
    _blake3_g(state, 2, 7, 8, 13, m[12], m[13])
    _blake3_g(state, 3, 4, 9, 14, m[14], m[15])


def _blake3_compress(
    cv: list[int], block_words: list[int], counter: int, block_len: int, flags: int
) -> list[int]:
    state = [
        cv[0], cv[1], cv[2], cv[3], cv[4], cv[5], cv[6], cv[7],
        _BLAKE3_IV[0], _BLAKE3_IV[1], _BLAKE3_IV[2], _BLAKE3_IV[3],
        counter & _MASK32,
        (counter >> 32) & _MASK32,
        block_len,
        flags,
    ]
    m = list(block_words)
    for r in range(7):
        _blake3_round(state, m)
        if r < 6:
            m = [m[i] for i in _BLAKE3_MSG_PERM]
    for i in range(8):
        state[i] ^= state[i + 8]
        state[i + 8] ^= cv[i]
    return state


def _words_from_le_bytes(data: bytes) -> list[int]:
    padded = data + b"\x00" * (_BLAKE3_BLOCK_LEN - len(data)) if len(data) < _BLAKE3_BLOCK_LEN else data
    return list(struct.unpack("<16I", padded[:_BLAKE3_BLOCK_LEN]))


class _Blake3Output:
    __slots__ = ("input_cv", "block_words", "counter", "block_len", "flags")

    def __init__(
        self, input_cv: list[int], block_words: list[int], counter: int, block_len: int, flags: int
    ) -> None:
        self.input_cv = input_cv
        self.block_words = block_words
        self.counter = counter
        self.block_len = block_len
        self.flags = flags

    def chaining_value(self) -> list[int]:
        return _blake3_compress(
            self.input_cv, self.block_words, self.counter, self.block_len, self.flags
        )[:8]

    def root_output_bytes(self, out_len: int = _BLAKE3_OUT_LEN) -> bytes:
        out = bytearray()
        out_block_counter = 0
        while len(out) < out_len:
            words = _blake3_compress(
                self.input_cv,
                self.block_words,
                out_block_counter,
                self.block_len,
                self.flags | _BLAKE3_ROOT,
            )
            for w in words:
                if len(out) >= out_len:
                    break
                out.extend(struct.pack("<I", w))
            out_block_counter += 1
        return bytes(out[:out_len])


class _Blake3ChunkState:
    __slots__ = ("cv", "chunk_counter", "block", "block_len", "blocks_compressed", "flags")

    def __init__(self, key_words: list[int], chunk_counter: int, flags: int) -> None:
        self.cv = list(key_words)
        self.chunk_counter = chunk_counter
        self.block = bytearray(_BLAKE3_BLOCK_LEN)
        self.block_len = 0
        self.blocks_compressed = 0
        self.flags = flags

    def length(self) -> int:
        return _BLAKE3_BLOCK_LEN * self.blocks_compressed + self.block_len

    def start_flag(self) -> int:
        return _BLAKE3_CHUNK_START if self.blocks_compressed == 0 else 0

    def update(self, data: memoryview) -> None:
        pos = 0
        n = len(data)
        while pos < n:
            if self.block_len == _BLAKE3_BLOCK_LEN:
                block_words = _words_from_le_bytes(bytes(self.block))
                self.cv = _blake3_compress(
                    self.cv,
                    block_words,
                    self.chunk_counter,
                    _BLAKE3_BLOCK_LEN,
                    self.flags | self.start_flag(),
                )[:8]
                self.blocks_compressed += 1
                self.block = bytearray(_BLAKE3_BLOCK_LEN)
                self.block_len = 0
            want = _BLAKE3_BLOCK_LEN - self.block_len
            take = min(want, n - pos)
            self.block[self.block_len : self.block_len + take] = data[pos : pos + take]
            self.block_len += take
            pos += take

    def output(self) -> _Blake3Output:
        return _Blake3Output(
            list(self.cv),
            _words_from_le_bytes(bytes(self.block)),
            self.chunk_counter,
            self.block_len,
            self.flags | self.start_flag() | _BLAKE3_CHUNK_END,
        )


def _parent_output(
    left_cv: list[int], right_cv: list[int], key_words: list[int], flags: int
) -> _Blake3Output:
    return _Blake3Output(
        list(key_words),
        left_cv + right_cv,
        0,
        _BLAKE3_BLOCK_LEN,
        _BLAKE3_PARENT | flags,
    )


class Blake3Hasher:
    """Streaming pure-Python BLAKE3 hasher (exact spec, stdlib-only)."""

    def __init__(self) -> None:
        self._key_words = list(_BLAKE3_IV)
        self._flags = 0
        self._chunk_state = _Blake3ChunkState(self._key_words, 0, self._flags)
        self._cv_stack: list[list[int]] = []

    def _add_chunk_cv(self, new_cv: list[int], total_chunks: int) -> None:
        while (total_chunks & 1) == 0:
            left = self._cv_stack.pop()
            new_cv = _parent_output(left, new_cv, self._key_words, self._flags).chaining_value()
            total_chunks >>= 1
        self._cv_stack.append(new_cv)

    def update(self, data: bytes | bytearray | memoryview) -> "Blake3Hasher":
        mv = memoryview(data)
        pos = 0
        n = len(mv)
        while pos < n:
            if self._chunk_state.length() == _BLAKE3_CHUNK_LEN:
                chunk_cv = self._chunk_state.output().chaining_value()
                total_chunks = self._chunk_state.chunk_counter + 1
                self._add_chunk_cv(chunk_cv, total_chunks)
                self._chunk_state = _Blake3ChunkState(self._key_words, total_chunks, self._flags)
            want = _BLAKE3_CHUNK_LEN - self._chunk_state.length()
            take = min(want, n - pos)
            self._chunk_state.update(mv[pos : pos + take])
            pos += take
        return self

    def digest(self, out_len: int = _BLAKE3_OUT_LEN) -> bytes:
        output = self._chunk_state.output()
        for parent_cv in reversed(self._cv_stack):
            output = _parent_output(parent_cv, output.chaining_value(), self._key_words, self._flags)
        return output.root_output_bytes(out_len)

    def hexdigest(self, out_len: int = _BLAKE3_OUT_LEN) -> str:
        return self.digest(out_len).hex()


def blake3_bytes(data: bytes) -> str:
    return Blake3Hasher().update(data).hexdigest()


def blake3_file(path: Path, *, max_full_bytes: int = 256 * 1024) -> str:
    """Hash file content with BLAKE3 (for very large binary textures, hashes header+tail+size)."""
    st = path.stat()
    size = st.st_size
    h = Blake3Hasher()
    if size <= max_full_bytes:
        with path.open("rb") as fh:
            while True:
                buf = fh.read(65536)
                if not buf:
                    break
                h.update(buf)
        return h.hexdigest()
    # Large binary asset fast-path: deterministic BLAKE3 over size + first 4 KiB + last 4 KiB
    h.update(struct.pack("<Q", size))
    with path.open("rb") as fh:
        h.update(fh.read(4096))
        fh.seek(max(0, size - 4096))
        h.update(fh.read(4096))
    return h.hexdigest()


# ---------------------------------------------------------------------------
# Incremental BLAKE3 bake manifest
# ---------------------------------------------------------------------------

def compute_bake_manifest(repo: Path, extra_roots: list[Path] | None = None) -> dict[str, Any]:
    """Build deterministic BLAKE3 manifest across art_baker sources, manifests, and shared PBR."""
    tracked: list[Path] = []
    if extra_roots is not None:
        for root in extra_roots:
            if root.is_file():
                tracked.append(root)
            elif root.is_dir():
                tracked.extend(sorted(p for p in root.rglob("*") if p.is_file()))
    else:
        for rel_dir, exts in (
            ("crates/art_baker/src", (".rs",)),
            ("crates/art_baker/fortran", (".f90", ".F90")),
            ("assets/kits/shared_pbr", (".ktx2",)),
        ):
            d = repo / rel_dir
            if d.is_dir():
                for p in sorted(d.rglob("*")):
                    if p.is_file() and p.suffix in exts:
                        tracked.append(p)
        for rel_file in (
            "assets/kits/fixture_catalog.json",
            "assets/kits/coastal.json",
            "assets/kits/survey.json",
            "assets/kits/characters/vat_manifest.json",
            "tools/validate_asset_library.py",
        ):
            fp = repo / rel_file
            if fp.is_file():
                tracked.append(fp)

    entries: dict[str, dict[str, Any]] = {}
    root_hasher = Blake3Hasher()
    for p in sorted(set(tracked)):
        rel = p.resolve().relative_to(repo.resolve()).as_posix()
        digest = blake3_file(p)
        size = p.stat().st_size
        entries[rel] = {"blake3": digest, "bytes": size}
        root_hasher.update(f"{rel}:{size}:{digest}\n".encode("utf-8"))

    return {
        "schema_version": 1,
        "hash_algorithm": "blake3",
        "file_count": len(entries),
        "root_blake3": root_hasher.hexdigest(),
        "files": entries,
    }


def diff_bake_manifests(previous: dict[str, Any] | None, current: dict[str, Any]) -> dict[str, Any]:
    if not previous or previous.get("hash_algorithm") != "blake3":
        return {
            "cache_hit": False,
            "reason": "no_prior_manifest",
            "changed_count": current["file_count"],
            "changed_sample": sorted(current["files"].keys())[:10],
        }
    if previous.get("root_blake3") == current.get("root_blake3"):
        return {
            "cache_hit": True,
            "reason": "root_blake3_match",
            "changed_count": 0,
            "changed_sample": [],
        }
    prev_files = previous.get("files", {})
    curr_files = current.get("files", {})
    changed: list[str] = []
    for k in sorted(set(prev_files.keys()) | set(curr_files.keys())):
        if prev_files.get(k) != curr_files.get(k):
            changed.append(k)
    return {
        "cache_hit": False,
        "reason": "inputs_modified",
        "changed_count": len(changed),
        "changed_sample": changed[:10],
    }


# ---------------------------------------------------------------------------
# Environment routing & 16C/32T parallel worker auto-scaling
# ---------------------------------------------------------------------------

def detect_hardware_parallelism(workers_override: int | None = None) -> dict[str, int]:
    logical = os.cpu_count() or 8
    if workers_override is not None:
        w = max(1, int(workers_override))
        return {
            "logical_cpus": logical,
            "build_jobs": w,
            "test_threads": max(1, min(w, 8)),
            "rayon_threads": w,
        }
    # Auto-scale cleanly for 16C/32T hosts (leave headroom for OS/GPU driver threads)
    if logical >= 24:
        build_jobs = 16
        test_threads = 8
        rayon_threads = 16
    elif logical >= 12:
        build_jobs = max(4, logical // 2)
        test_threads = max(2, logical // 4)
        rayon_threads = build_jobs
    elif logical >= 4:
        build_jobs = max(2, logical - 1)
        test_threads = 2
        rayon_threads = build_jobs
    else:
        build_jobs = 1
        test_threads = 1
        rayon_threads = 1
    return {
        "logical_cpus": logical,
        "build_jobs": build_jobs,
        "test_threads": test_threads,
        "rayon_threads": rayon_threads,
    }


def resolve_build_env(
    repo: Path,
    workers_override: int | None = None,
    *,
    create_dirs: bool = True,
) -> tuple[dict[str, str], dict[str, Any]]:
    env = os.environ.copy()
    par = detect_hardware_parallelism(workers_override)

    sl_target = env.get("SL_TARGET_DIR")
    existing_target = env.get("CARGO_TARGET_DIR")
    if sl_target:
        target_dir = sl_target
    elif existing_target:
        target_dir = existing_target
    elif os.name == "nt" and Path("E:\\").exists():
        target_dir = r"E:\Dev\sl_target"
    else:
        target_dir = str(repo / ".sl_target")

    sl_tmp = env.get("SL_TMP_DIR")
    existing_tmp = env.get("TEMP") or env.get("TMP")
    if sl_tmp:
        tmp_dir = sl_tmp
    elif os.name == "nt" and Path("E:\\").exists():
        if existing_tmp and existing_tmp.upper().startswith("E:\\"):
            tmp_dir = existing_tmp
        else:
            tmp_dir = r"E:\Dev\sl_tmp"
    else:
        tmp_dir = existing_tmp or tempfile.gettempdir()

    if create_dirs:
        Path(target_dir).mkdir(parents=True, exist_ok=True)
        Path(tmp_dir).mkdir(parents=True, exist_ok=True)

    env["CARGO_TARGET_DIR"] = target_dir
    env["TEMP"] = tmp_dir
    env["TMP"] = tmp_dir
    if not env.get("ART_BAKER_BIN"):
        exe = "art_baker.exe" if os.name == "nt" else "art_baker"
        for profile in ("release", "debug"):
            cand = Path(target_dir) / profile / exe
            if cand.is_file():
                env["ART_BAKER_BIN"] = str(cand)
                break
    env["CARGO_BUILD_JOBS"] = str(par["build_jobs"])
    env["RUST_TEST_THREADS"] = str(par["test_threads"])
    env["RAYON_NUM_THREADS"] = str(par["rayon_threads"])
    env["SURVIVAL_LAB_WORKERS"] = str(par["build_jobs"])
    env["OMP_NUM_THREADS"] = "1"
    env["OPENBLAS_NUM_THREADS"] = "1"
    env["MKL_NUM_THREADS"] = "1"

    meta = {
        "cargo_target_dir": target_dir,
        "temp_dir": tmp_dir,
        **par,
    }
    return env, meta


# ---------------------------------------------------------------------------
# Telemetry metric harvesting & regression floors
# ---------------------------------------------------------------------------

_QA_METRIC_RE = re.compile(
    r"\b(QA_T[123]_METRIC)\s+name=([^\s]+)\s+value=([-+]?[0-9]*\.?[0-9]+(?:[eE][-+]?[0-9]+)?)\s+"
    r"unit=([^\s]+)(?:\s+pass=(true|false))?"
)

# Regression floors for `bench` and `qa` Tier 2 evaluation:
# (op, threshold, unit, description) where op is "le" (value <= threshold) or "ge" (value >= threshold)
REGRESSION_FLOORS: dict[str, tuple[str, float, str, str]] = {
    "acoustics_simd_64x64_us": ("le", 10.0, "us", "AVX-512F/AVX2 64x64 ray acoustics packet"),
    "slisp_policy_102k_us": ("le", 150.0, "us", "SLISP01 102.4k-resident AVX-512F policy lowering"),
    "hybrid_ring_ttn_420_kb": ("le", 128.0, "KB", "HybridRingTtn 420-node memory ceiling"),
    "ttn_simd_15k_steps_us": ("le", 300.0, "us", "16-lane AVX2+FMA HybridRingTtn 15k steps"),
    "sim_event_wheel_50k_ms": ("le", 25.0, "ms", "4096-slot SimEventWheel 50k event drain"),
    "p19_survey_overall_fit": ("ge", 0.90, "ratio", "P19 UN-guided survey 12/12 balanced fit"),
    "p7_wirecost_cut_pct": ("le", 20.0, "pct", "P7 Euclidean wire-cost Compact-KL cut"),
    "slgi01_packed_bytes": ("le", 3072.0, "B", "SLGI01 chi=6 TT-SVD container size"),
    "slgi01_compression_ratio": ("ge", 16.0, "x", "SLGI01 compression vs dense f16"),
    "slgi01_amortized_fmas": ("le", 6.0, "fma", "SLGI01 per-frame amortized FMA budget"),
    "movie_vbmi_gbps": ("ge", 20.0, "GB/s", "AVX-512VBMI RGBA8->RGB24 frame compactor"),
}


def parse_qa_metrics(output: str) -> list[dict[str, Any]]:
    metrics: list[dict[str, Any]] = []
    for m in _QA_METRIC_RE.finditer(output):
        tag, name, val_s, unit, pass_s = m.groups()
        val = float(val_s)
        rec: dict[str, Any] = {
            "tag": tag,
            "name": name,
            "value": val,
            "unit": unit,
            "reported_pass": (pass_s != "false") if pass_s is not None else True,
        }
        floor = REGRESSION_FLOORS.get(name)
        if floor is not None:
            op, thr, _, desc = floor
            floor_ok = (val <= thr) if op == "le" else (val >= thr)
            rec["floor_op"] = op
            rec["floor_threshold"] = thr
            rec["floor_desc"] = desc
            rec["floor_pass"] = floor_ok
            rec["pass"] = rec["reported_pass"] and floor_ok
        else:
            rec["pass"] = rec["reported_pass"]
        metrics.append(rec)
    return metrics


def evaluate_regression_floors(metrics: list[dict[str, Any]]) -> dict[str, Any]:
    checked = 0
    failed: list[str] = []
    for rec in metrics:
        if "floor_pass" in rec:
            checked += 1
            if not rec["floor_pass"]:
                op_sym = "<=" if rec["floor_op"] == "le" else ">="
                failed.append(
                    f"{rec['name']}={rec['value']}{rec['unit']} violates {op_sym} {rec['floor_threshold']}"
                )
        elif not rec.get("pass", True):
            failed.append(f"{rec['name']} reported pass=false")
    return {"checked": checked, "failed_count": len(failed), "failures": failed, "ok": len(failed) == 0}


# ---------------------------------------------------------------------------
# Execution engine & step model
# ---------------------------------------------------------------------------

@dataclass
class StepSpec:
    step_id: str
    tier: int
    name: str
    cmd: list[str]
    optional_path: str | None = None
    timeout_s: float = 600.0


@dataclass
class StepResult:
    step_id: str
    tier: int
    name: str
    cmd: list[str]
    status: str  # "pass" | "fail" | "skip" | "planned"
    exit_code: int
    duration_s: float
    stdout_tail: str = ""
    stderr_tail: str = ""
    metrics: list[dict[str, Any]] = field(default_factory=list)
    note: str = ""


def _tail_lines(text: str, max_lines: int = 20) -> str:
    lines = text.strip().splitlines()
    if len(lines) <= max_lines:
        return "\n".join(lines)
    return "\n".join(lines[-max_lines:])


def run_step(
    spec: StepSpec,
    *,
    repo: Path,
    env: dict[str, str],
    dry_run: bool,
) -> StepResult:
    if spec.optional_path is not None and not (repo / spec.optional_path).exists():
        return StepResult(
            step_id=spec.step_id,
            tier=spec.tier,
            name=spec.name,
            cmd=spec.cmd,
            status="planned" if dry_run else "skip",
            exit_code=0,
            duration_s=0.0,
            note=f"optional target not present in checkout: {spec.optional_path}",
        )

    if dry_run:
        return StepResult(
            step_id=spec.step_id,
            tier=spec.tier,
            name=spec.name,
            cmd=spec.cmd,
            status="planned",
            exit_code=0,
            duration_s=0.0,
            note="dry-run / plan-only",
        )

    t0 = time.perf_counter()
    try:
        proc = subprocess.run(
            spec.cmd,
            cwd=str(repo),
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=spec.timeout_s,
            check=False,
        )
        dt = time.perf_counter() - t0
        combined = (proc.stdout or "") + "\n" + (proc.stderr or "")
        metrics = parse_qa_metrics(combined)
        status = "pass" if proc.returncode == 0 else "fail"
        return StepResult(
            step_id=spec.step_id,
            tier=spec.tier,
            name=spec.name,
            cmd=spec.cmd,
            status=status,
            exit_code=proc.returncode,
            duration_s=round(dt, 3),
            stdout_tail=_tail_lines(proc.stdout or ""),
            stderr_tail=_tail_lines(proc.stderr or ""),
            metrics=metrics,
        )
    except subprocess.TimeoutExpired:
        dt = time.perf_counter() - t0
        return StepResult(
            step_id=spec.step_id,
            tier=spec.tier,
            name=spec.name,
            cmd=spec.cmd,
            status="fail",
            exit_code=124,
            duration_s=round(dt, 3),
            note=f"timed out after {spec.timeout_s:.0f}s",
        )
    except FileNotFoundError as exc:
        dt = time.perf_counter() - t0
        return StepResult(
            step_id=spec.step_id,
            tier=spec.tier,
            name=spec.name,
            cmd=spec.cmd,
            status="fail",
            exit_code=127,
            duration_s=round(dt, 3),
            note=f"executable not found: {exc}",
        )


# ---------------------------------------------------------------------------
# Subcommand plan builders
# ---------------------------------------------------------------------------

def build_bake_steps(
    *,
    python_exe: str,
    fab_out: Path,
    fortran: bool,
) -> list[StepSpec]:
    steps = [
        StepSpec(
            step_id="bake.art_baker_tests",
            tier=0,
            name="art_baker unit & Fab taxonomy tests",
            cmd=["cargo", "test", "-p", "art_baker"],
        ),
        StepSpec(
            step_id="bake.ontology_parity",
            tier=0,
            name="art_baker dump-material-ontology shared_pbr parity",
            cmd=[
                "cargo",
                "run",
                "-p",
                "art_baker",
                "--",
                "dump-material-ontology",
                "--verify-shared-pbr",
                "assets/kits/shared_pbr",
            ],
        ),
    ]
    if fortran:
        steps.append(
            StepSpec(
                step_id="bake.fortran_gi",
                tier=0,
                name="Optional Fortran 2018 radiosity & SLGI01 bridge tests",
                cmd=["cargo", "test", "-p", "art_baker", "--lib", "fortran_gi", "--", "--nocapture"],
            )
        )
    steps.append(
        StepSpec(
            step_id="bake.fab_audit",
            tier=0,
            name="Asset library 8 CI gates + 9-dimension UE Fab scorecard",
            cmd=[
                python_exe,
                "tools/validate_asset_library.py",
                "--fab-audit",
                str(fab_out),
            ],
        )
    )
    return steps


def build_verify_steps(
    *,
    tier: int,
    python_exe: str,
    fab_out: Path,
) -> list[StepSpec]:
    steps: list[StepSpec] = [
        StepSpec("t0.fmt", 0, "Workspace cargo fmt --check", ["cargo", "fmt", "--all", "--", "--check"]),
        StepSpec(
            "t0.clippy_lib",
            0,
            "Workspace cargo clippy --lib -D warnings",
            ["cargo", "clippy", "--workspace", "--lib", "--", "-D", "warnings"],
        ),
        StepSpec("t0.art_baker", 0, "art_baker unit tests", ["cargo", "test", "-p", "art_baker"]),
        StepSpec(
            "t0.acoustics_simd",
            0,
            "sandbox_world AVX-512F acoustics_simd unit tests",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "acoustics_simd"],
        ),
        StepSpec(
            "t0.policy_simd",
            0,
            "sandbox_world AVX-512F policy_simd unit tests",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "policy_simd"],
        ),
        StepSpec(
            "t0.slisp01",
            0,
            "sandbox_world SLISP01 compiler & sandbox tests",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "survival_lisp"],
        ),
        StepSpec(
            "t0.tensor_network",
            0,
            "sandbox_world ChristallerTtn + HybridRingTtn tests",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "tensor_network"],
        ),
        StepSpec(
            "t0.ttn_simd",
            0,
            "sandbox_world 16-lane ttn_simd tests",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "ttn_simd"],
        ),
        StepSpec(
            "t0.timing_wheel",
            0,
            "sandbox_world 4096-slot SimEventWheel tests",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "tiers"],
        ),
        StepSpec(
            "t0.smooth_gi_tt",
            0,
            "bevy_client SLGI01 SmoothGiTensorTrain SIMD tests",
            ["cargo", "test", "-p", "bevy_client", "--lib", "smooth_gi_tt"],
        ),
        StepSpec(
            "t0.movie_vbmi",
            0,
            "bevy_client AVX-512VBMI frame compactor tests",
            ["cargo", "test", "-p", "bevy_client", "--lib", "native_movie::simd"],
        ),
        StepSpec(
            "t0.fab_audit",
            0,
            "Asset library 8 CI gates + 9-dim UE Fab audit",
            [python_exe, "tools/validate_asset_library.py", "--fab-audit", str(fab_out)],
        ),
        StepSpec(
            "t0.visual_diff_selftest",
            0,
            "Dual-GPU visual diff / CIE Lab / prepass truth self-test",
            [python_exe, "tools/ci_dual_gpu_visual_diff.py", "--self-test"],
        ),
    ]

    if tier >= 1:
        steps.extend([
            StepSpec(
                "t1.gates_g1_g8",
                1,
                "bevy_client G1-G8 + P24/W15 live-wiring integration gates",
                ["cargo", "test", "-p", "bevy_client", "--test", "advanced_critic_gates_g1_g8"],
            ),
            StepSpec(
                "t1.animation_critic",
                1,
                "sandbox_world embodied locomotion A1-A36 critic & biomech_v12",
                ["cargo", "test", "-p", "sandbox_world", "--lib", "animation_critic"],
            ),
            StepSpec(
                "t1.consolidated_gates",
                1,
                "bevy_client T1 consolidated SIMD/TN/Movie gates",
                ["cargo", "test", "-p", "bevy_client", "--test", "qa_tier1_consolidated_gates", "--", "--nocapture"],
                optional_path="crates/bevy_client/tests/qa_tier1_consolidated_gates.rs",
            ),
            StepSpec(
                "t1.domain_ontology",
                1,
                "sandbox_world domain-knowledge & A01-A08 axiomatic ontology",
                ["cargo", "test", "-p", "sandbox_world", "--lib", "axiomatic_ontology"],
            ),
            StepSpec(
                "t1.roads_passages",
                1,
                "worldgen civil road cross-sections & passage topology",
                ["cargo", "test", "-p", "worldgen", "--lib", "urban_v3_ribbons"],
            ),
            StepSpec(
                "t1.passage_audit",
                1,
                "worldgen continuous exterior-to-interior PassageTopologyAudit",
                ["cargo", "test", "-p", "worldgen", "--lib", "passage_audit"],
                optional_path="crates/worldgen/src/regional/passage_audit.rs",
            ),
            StepSpec(
                "t1.save_unification",
                1,
                "sandbox_world SLSAVE01 + JSON save unification",
                ["cargo", "test", "-p", "sandbox_world", "--test", "save_unification_v54"],
            ),
            StepSpec(
                "t1.locomotion_driving",
                1,
                "sandbox_world driving, transit & plaza locomotion",
                ["cargo", "test", "-p", "sandbox_world", "--test", "driving_transit_plaza_snapshot_v54"],
            ),
            StepSpec(
                "t1.headless_plugins",
                1,
                "bevy_client headless ECS plugins & schedule ambiguity guard",
                ["cargo", "test", "-p", "bevy_client", "--test", "headless_plugins"],
            ),
        ])

    if tier >= 2:
        steps.extend([
            StepSpec(
                "t2.polyglot_roofline",
                2,
                "sandbox_world T2 release polyglot/SIMD/TN/TimingWheel roofline",
                [
                    "cargo",
                    "test",
                    "-p",
                    "sandbox_world",
                    "--test",
                    "qa_tier2_polyglot_roofline",
                    "--release",
                    "--",
                    "--nocapture",
                ],
                optional_path="crates/sandbox_world/tests/qa_tier2_polyglot_roofline.rs",
            ),
            StepSpec(
                "t2.client_t1_release",
                2,
                "bevy_client T1 consolidated gates (--release telemetry)",
                [
                    "cargo",
                    "test",
                    "-p",
                    "bevy_client",
                    "--test",
                    "qa_tier1_consolidated_gates",
                    "--release",
                    "--",
                    "--nocapture",
                ],
                optional_path="crates/bevy_client/tests/qa_tier1_consolidated_gates.rs",
            ),
        ])

    return steps


def build_bench_steps() -> list[StepSpec]:
    return [
        StepSpec(
            "bench.polyglot_roofline",
            2,
            "Release T2 polyglot + TN + TimingWheel roofline suite",
            [
                "cargo",
                "test",
                "-p",
                "sandbox_world",
                "--test",
                "qa_tier2_polyglot_roofline",
                "--release",
                "--",
                "--nocapture",
            ],
            optional_path="crates/sandbox_world/tests/qa_tier2_polyglot_roofline.rs",
        ),
        StepSpec(
            "bench.acoustics_simd",
            2,
            "Release AVX-512F acoustics packet benchmark",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "acoustics_simd", "--release", "--", "--nocapture"],
        ),
        StepSpec(
            "bench.ttn_simd",
            2,
            "Release 16-lane AVX2+FMA HybridRingTtn benchmark",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "ttn_simd", "--release", "--", "--nocapture"],
        ),
        StepSpec(
            "bench.timing_wheel",
            2,
            "Release 4096-slot SimEventWheel benchmark",
            ["cargo", "test", "-p", "sandbox_world", "--lib", "tiers", "--release", "--", "--nocapture"],
        ),
        StepSpec(
            "bench.movie_vbmi",
            2,
            "Release AVX-512VBMI RGBA8->RGB24 compactor benchmark",
            ["cargo", "test", "-p", "bevy_client", "--lib", "native_movie::simd", "--release", "--", "--nocapture"],
        ),
        StepSpec(
            "bench.smooth_gi_tt",
            2,
            "Release SLGI01 SmoothGiTensorTrain SIMD benchmark",
            ["cargo", "test", "-p", "bevy_client", "--lib", "smooth_gi_tt_simd", "--release", "--", "--nocapture"],
        ),
    ]


# ---------------------------------------------------------------------------
# Capture + ffprobe / 0-black-frame audit
# ---------------------------------------------------------------------------

def audit_mp4_ffprobe_and_black_frames(mp4_path: Path) -> dict[str, Any]:
    """Run ffprobe stream audit + ffmpeg blackdetect check (0 black frames gate)."""
    ffprobe = shutil.which("ffprobe")
    ffmpeg = shutil.which("ffmpeg")
    if not mp4_path.is_file():
        return {"ok": False, "error": f"missing capture file: {mp4_path}"}
    if not ffprobe or not ffmpeg:
        return {
            "ok": False,
            "error": "ffmpeg/ffprobe not found on PATH",
            "bytes": mp4_path.stat().st_size,
        }

    probe = subprocess.run(
        [
            ffprobe,
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            str(mp4_path),
        ],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=60,
        check=False,
    )
    if probe.returncode != 0:
        return {"ok": False, "error": f"ffprobe failed: {probe.stderr.strip()}"}

    info = json.loads(probe.stdout)
    streams = info.get("streams", [])
    v_stream = next((s for s in streams if s.get("codec_type") == "video"), None)
    a_stream = next((s for s in streams if s.get("codec_type") == "audio"), None)

    black = subprocess.run(
        [
            ffmpeg,
            "-v",
            "info",
            "-i",
            str(mp4_path),
            "-vf",
            "blackdetect=d=0.03:pix_th=0.05",
            "-f",
            "null",
            "-",
        ],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=120,
        check=False,
    )
    black_events = re.findall(r"black_start:([0-9.]+)\s+black_end:([0-9.]+)\s+black_duration:([0-9.]+)", black.stderr)
    black_count = len(black_events)

    duration_s = float(info.get("format", {}).get("duration", 0.0) or 0.0)
    width = int(v_stream.get("width", 0)) if v_stream else 0
    height = int(v_stream.get("height", 0)) if v_stream else 0
    fps_raw = v_stream.get("avg_frame_rate", "0/1") if v_stream else "0/1"
    fps = 0.0
    if "/" in fps_raw:
        num, den = fps_raw.split("/", 1)
        fps = float(num) / float(den) if float(den) > 0 else 0.0

    ok = (
        v_stream is not None
        and width > 0
        and height > 0
        and duration_s > 0.5
        and black_count == 0
    )
    return {
        "ok": ok,
        "path": str(mp4_path),
        "bytes": mp4_path.stat().st_size,
        "width": width,
        "height": height,
        "fps": round(fps, 2),
        "duration_s": round(duration_s, 2),
        "video_codec": v_stream.get("codec_name") if v_stream else None,
        "audio_codec": a_stream.get("codec_name") if a_stream else None,
        "black_frame_segments": black_count,
    }


def build_capture_steps(
    *,
    out_dir: Path,
    seed: int,
    duration_s: int,
    fps: int,
) -> tuple[list[StepSpec], Path]:
    plate_dir = out_dir / "plate_b_courtyard"
    mp4_path = out_dir / f"plate_b_courtyard_{fps}fps.mp4"
    steps = [
        StepSpec(
            step_id="t3.sandbox_capture",
            tier=3,
            name=f"Native sandbox.exe Plate B/courtyard {fps} fps AVX-512VBMI MP4 capture",
            cmd=[
                "cargo",
                "run",
                "--release",
                "-p",
                "bevy_client",
                "--bin",
                "sandbox",
                "--locked",
                "--",
                "--region",
                "--pcg-v2",
                "--non-grid-towns",
                "--visit",
                "civic",
                "--seed",
                str(seed),
                "--hide-hud",
                "--walkthrough",
                str(duration_s),
                "--capture",
                str(plate_dir),
                "--record",
                str(mp4_path),
                "--record-fps",
                str(fps),
                "--capture-fixed",
            ],
            timeout_s=900.0,
        )
    ]
    return steps, mp4_path


# ---------------------------------------------------------------------------
# Cleanup subcommand
# ---------------------------------------------------------------------------

_STAGED_MOVIE = re.compile(r"\.movie-([1-9]\d{0,9})-\d+\.partial\.mp4")
_STAGED_CACHE = re.compile(
    r"(?:atlas-\d+-v\d+|region-\d+-v\d+(?:-archive)?)"
    r"(?:-f(?:[0-9a-f]{8}|[1-9a-f][0-9a-f]{8,15}))?(?:-legacy)?\.bin\.tmp\.([1-9]\d{0,9})\.\d+(?:\.[0-9a-f]{8})?"
)


def _owner_exited(pid: int) -> bool:
    """Only reap a staged file when we can positively establish its writer is gone."""
    if not 1 <= pid <= 0x7FFFFFFF:
        return False
    if os.name == "nt":
        # os.kill(pid, 0) is destructive on Windows. Request only a wait handle.
        import ctypes
        from ctypes import wintypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        kernel.OpenProcess.restype = wintypes.HANDLE
        kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
        kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        handle = kernel.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
        if not handle:
            return ctypes.get_last_error() == 87  # ERROR_INVALID_PARAMETER, no such PID
        try:
            return kernel.WaitForSingleObject(handle, 0) == 0
        finally:
            kernel.CloseHandle(handle)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
    except OSError:
        pass
    return False


def _direct_path(path: Path) -> bool:
    try:
        return path.resolve(strict=True) == path and not path.is_symlink()
    except (OSError, RuntimeError):
        return False  # Broken link, symlink loop or inaccessible parent.


def _cleanup_candidates(repo: Path, windows_local: Path | None):
    """Yield individual generated files and minimum ages. Never recurse through junctions."""
    local = repo / "local"
    for folder, dirs, names in os.walk(local, followlinks=False):
        base = Path(folder)
        if not _direct_path(base):
            dirs.clear()
            continue
        dirs[:] = sorted(d for d in dirs if d not in {".git", ".worktrees"}
                         and _direct_path(base / d))
        for name in sorted(names):
            match = _STAGED_MOVIE.fullmatch(name)
            if base == local / "cache":
                match = match or _STAGED_CACHE.fullmatch(name)
            if match:
                yield base / name, 3600, int(match[1])
            elif base == local / "tmp" and name.endswith(".tmp"):
                yield base / name, 86400, None

    # This is the only module emitted by our optional Fortran build.
    for base in (repo, repo / "crates/art_baker", repo / "crates/art_baker/fortran"):
        yield base / "sl_afterlight_radiosity.mod", 86400, None

    if windows_local is not None:
        # Explicit opt-in only. No app profiles, installers, dump files or active build caches.
        for sub, pattern in (
            ("NVIDIA/DXCache", r"[0-9a-fA-F]{16}\.(?:nvph|nvps)"),
            ("Temp", r"wct[0-9a-fA-F]{1,4}\.tmp"),
        ):
            base = windows_local / sub
            if base.is_dir() and _direct_path(base):
                try:
                    for path in sorted(base.iterdir()):
                        if re.fullmatch(pattern, path.name):
                            yield path, 14 * 86400, None
                except (FileNotFoundError, PermissionError):
                    continue


def run_cleanup(repo: Path, *, dry_run: bool, windows_local: Path | None = None) -> dict[str, Any]:
    removed: list[str] = []
    preview: list[dict[str, Any]] = []
    reclaimed_bytes = 0
    errors: list[str] = []
    skipped = 0
    now = time.time()
    for item, age, pid in _cleanup_candidates(repo.resolve(), windows_local):
        try:
            if not item.is_file() or not _direct_path(item):
                continue
            info = item.stat()
            if info.st_mtime > now - age or info.st_nlink != 1 or (pid is not None and not _owner_exited(pid)):
                skipped += 1
                continue
            if dry_run:
                preview.append({"path": str(item), "bytes": info.st_size})
            else:
                latest = item.stat()
                if (latest != info or latest.st_mtime_ns != info.st_mtime_ns
                        or not _direct_path(item)):
                    skipped += 1
                    continue
                item.unlink()
                removed.append(str(item))
            reclaimed_bytes += info.st_size
        except (FileNotFoundError, PermissionError):
            skipped += 1
        except OSError as exc:
            errors.append(f"{item}: {exc}")

    disks: dict[str, dict[str, float]] = {}
    drives = ["C:\\", "E:\\"] if os.name == "nt" else ["/"]
    for drv in drives:
        if Path(drv).exists():
            usage = shutil.disk_usage(drv)
            disks[drv.rstrip("\\")] = {
                "free_gib": round(usage.free / (1024 ** 3), 2),
                "total_gib": round(usage.total / (1024 ** 3), 2),
                "used_pct": round((usage.used / usage.total) * 100.0, 1) if usage.total else 0.0,
            }

    return {
        "ok": len(errors) == 0,
        "dry_run": dry_run,
        "skipped_count": skipped,
        "candidate_count": len(preview) if dry_run else len(removed),
        "preview": preview,
        "candidate_bytes": reclaimed_bytes,
        "removed_count": len(removed),
        "reclaimed_mib": 0 if dry_run else round(reclaimed_bytes / (1024 ** 2), 2),
        "removed": removed,
        "errors": errors,
        "disks": disks,
    }


# ---------------------------------------------------------------------------
# Unified QA report JSON + standalone self-contained HTML scorecard
# ---------------------------------------------------------------------------

def render_qa_scorecard_html(report: dict[str, Any]) -> str:
    overall_ok = bool(report.get("ok", False))
    dry_run = bool(report.get("dry_run", False))
    badge_text = "PLAN ONLY" if dry_run else ("PASS" if overall_ok else "FAIL")
    badge_cls = "plan" if dry_run else ("pass" if overall_ok else "fail")

    steps = report.get("steps", [])
    metrics = report.get("metrics", [])
    fab = report.get("fab_summary") or {}
    env_meta = report.get("environment") or {}
    floors = report.get("regression_floors") or {}

    passed_steps = sum(1 for s in steps if s.get("status") == "pass")
    failed_steps = sum(1 for s in steps if s.get("status") == "fail")
    total_dur = sum(float(s.get("duration_s", 0.0)) for s in steps)

    step_rows = []
    for s in steps:
        st = str(s.get("status", "unknown"))
        cmd_str = " ".join(str(x) for x in s.get("cmd", []))
        note = str(s.get("note", ""))
        step_rows.append(
            f"<tr>"
            f"<td><span class='pill tier'>T{int(s.get('tier', 0))}</span></td>"
            f"<td><code>{html.escape(str(s.get('step_id', '')))}</code></td>"
            f"<td>{html.escape(str(s.get('name', '')))}</td>"
            f"<td><span class='pill {html.escape(st)}'>{html.escape(st.upper())}</span></td>"
            f"<td class='num'>{float(s.get('duration_s', 0.0)):.2f}s</td>"
            f"<td class='cmd'><code>{html.escape(cmd_str)}</code>"
            f"{('<div class=note>' + html.escape(note) + '</div>') if note else ''}</td>"
            f"</tr>"
        )

    metric_rows = []
    for m in metrics:
        ok_m = bool(m.get("pass", True))
        floor_txt = "—"
        if "floor_threshold" in m:
            op_s = "<=" if m.get("floor_op") == "le" else ">="
            floor_txt = f"{op_s} {m['floor_threshold']} {m.get('unit', '')}"
        metric_rows.append(
            f"<tr>"
            f"<td><code>{html.escape(str(m.get('name', '')))}</code></td>"
            f"<td class='num'><strong>{m.get('value')}</strong> {html.escape(str(m.get('unit', '')))}</td>"
            f"<td class='num'>{html.escape(floor_txt)}</td>"
            f"<td><span class='pill {'pass' if ok_m else 'fail'}'>{'PASS' if ok_m else 'FAIL'}</span></td>"
            f"<td>{html.escape(str(m.get('floor_desc', m.get('tag', ''))))}</td>"
            f"</tr>"
        )

    fab_rows = []
    dims = fab.get("dimensions", {})
    for dim_key, dim_val in dims.items():
        if isinstance(dim_val, dict):
            d_pass = int(dim_val.get("pass", 0))
            d_warn = int(dim_val.get("warn", 0))
            d_fail = int(dim_val.get("fail", 0))
            detail = html.escape(str(dim_val.get("summary", "")))
            pill_cls = "fail" if d_fail > 0 else ("warn" if d_warn > 0 else "pass")
            fab_rows.append(
                f"<tr>"
                f"<td><code>{html.escape(dim_key)}</code></td>"
                f"<td class='num'>{d_pass}</td>"
                f"<td class='num'>{d_warn}</td>"
                f"<td class='num'>{d_fail}</td>"
                f"<td><span class='pill {pill_cls}'>{'FAIL' if d_fail else ('WARN' if d_warn else 'PASS')}</span></td>"
                f"<td>{detail}</td>"
                f"</tr>"
            )

    fab_section = (
        f"<section><h2>UE Fab 9-Dimension Asset Scorecard ({int(fab.get('glb_count', 0))} GLBs)</h2>"
        f"<table><thead><tr><th>Dimension</th><th class='num'>Pass</th><th class='num'>Warn</th>"
        f"<th class='num'>Fail</th><th>Status</th><th>Summary</th></tr></thead>"
        f"<tbody>{''.join(fab_rows)}</tbody></table></section>"
        if fab_rows
        else ""
    )

    metric_section = (
        f"<section><h2>Polyglot / SIMD / TN Roofline Telemetry ({len(metrics)} metrics, "
        f"floors={'OK' if floors.get('ok', True) else 'FAIL'})</h2>"
        f"<table><thead><tr><th>Metric</th><th class='num'>Measured</th><th class='num'>Floor</th>"
        f"<th>Status</th><th>Description</th></tr></thead>"
        f"<tbody>{''.join(metric_rows)}</tbody></table></section>"
        if metric_rows
        else ""
    )

    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Survival Lab QA Scorecard — {html.escape(str(report.get('command', 'qa')))}</title>
<style>
:root {{
  --bg: #0f1419; --panel: #161d26; --border: #273241; --ink: #e8eef5; --muted: #8ea0b5;
  --pass: #22c55e; --warn: #eab308; --fail: #ef4444; --plan: #38bdf8;
}}
* {{ box-sizing: border-box; }}
body {{ margin: 0; padding: 24px; background: var(--bg); color: var(--ink); font: 14px/1.5 -apple-system, Segoe UI, Roboto, sans-serif; }}
header {{ display: flex; justify-content: space-between; align-items: center; gap: 16px; border-bottom: 1px solid var(--border); padding-bottom: 16px; margin-bottom: 20px; }}
h1 {{ margin: 0; font-size: 20px; letter-spacing: 0.02em; }}
h2 {{ margin: 0 0 12px 0; font-size: 15px; color: var(--ink); }}
.meta {{ color: var(--muted); font-size: 12px; margin-top: 4px; }}
.cards {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 12px; margin-bottom: 20px; }}
.card {{ background: var(--panel); border: 1px solid var(--border); border-radius: 8px; padding: 14px; }}
.card .label {{ color: var(--muted); font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; }}
.card .val {{ font-size: 22px; font-weight: 700; margin-top: 4px; }}
section {{ background: var(--panel); border: 1px solid var(--border); border-radius: 8px; padding: 16px; margin-bottom: 16px; overflow-x: auto; }}
table {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
th, td {{ text-align: left; padding: 8px 10px; border-bottom: 1px solid var(--border); vertical-align: top; }}
th {{ color: var(--muted); font-weight: 600; font-size: 11px; text-transform: uppercase; letter-spacing: 0.05em; }}
td.num, th.num {{ text-align: right; white-space: nowrap; }}
td.cmd code {{ font-size: 11px; color: #b9cde2; word-break: break-all; }}
.note {{ color: var(--muted); font-size: 11px; margin-top: 2px; }}
.pill {{ display: inline-block; padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 700; letter-spacing: 0.04em; }}
.pill.pass {{ background: rgba(34,197,94,.16); color: var(--pass); border: 1px solid rgba(34,197,94,.4); }}
.pill.warn {{ background: rgba(234,179,8,.16); color: var(--warn); border: 1px solid rgba(234,179,8,.4); }}
.pill.fail {{ background: rgba(239,68,68,.16); color: var(--fail); border: 1px solid rgba(239,68,68,.4); }}
.pill.plan, .pill.planned, .pill.skip {{ background: rgba(56,189,248,.16); color: var(--plan); border: 1px solid rgba(56,189,248,.4); }}
.pill.tier {{ background: rgba(148,163,184,.16); color: #cbd5e1; }}
</style>
</head>
<body>
<header>
  <div>
    <h1>Survival Lab — Consolidated QA Scorecard</h1>
    <div class="meta">Generated {html.escape(str(report.get('timestamp_utc', '')))} · Command: <code>{html.escape(str(report.get('command', '')))}</code> · Target: <code>{html.escape(str(env_meta.get('cargo_target_dir', '')))}</code></div>
  </div>
  <span class="pill {badge_cls}" style="font-size:14px;padding:6px 14px;">{badge_text}</span>
</header>
<div class="cards">
  <div class="card"><div class="label">Tier Coverage</div><div class="val">T0..T{int(report.get('tier', 0))}</div></div>
  <div class="card"><div class="label">Steps Passed</div><div class="val">{passed_steps} / {len(steps)}</div></div>
  <div class="card"><div class="label">Failures</div><div class="val" style="color:{'var(--fail)' if failed_steps else 'var(--pass)'}">{failed_steps}</div></div>
  <div class="card"><div class="label">Parallelism</div><div class="val">{int(env_meta.get('build_jobs', 1))}J / {int(env_meta.get('logical_cpus', 1))}T</div></div>
  <div class="card"><div class="label">Elapsed</div><div class="val">{total_dur:.2f}s</div></div>
</div>
{fab_section}
{metric_section}
<section>
  <h2>Execution Ledger ({len(steps)} steps)</h2>
  <table>
    <thead><tr><th>Tier</th><th>Step</th><th>Description</th><th>Status</th><th class="num">Time</th><th>Command</th></tr></thead>
    <tbody>{''.join(step_rows)}</tbody>
  </table>
</section>
</body>
</html>
"""


def write_unified_qa_artifacts(out_dir: Path, report: dict[str, Any]) -> tuple[Path, Path]:
    out_dir.mkdir(parents=True, exist_ok=True)
    json_path = out_dir / "qa_report.json"
    html_path = out_dir / "qa_scorecard.html"
    json_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    html_path.write_text(render_qa_scorecard_html(report), encoding="utf-8")
    return json_path, html_path


# ---------------------------------------------------------------------------
# Argument parser
# ---------------------------------------------------------------------------

def build_arg_parser() -> argparse.ArgumentParser:
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--dry-run", "--plan-only", dest="dry_run", action="store_true", default=False, help="Print exact plan without executing commands")
    common.add_argument("--repo", type=Path, default=None, help="Repository root (defaults to parent of tools/)")

    ap = argparse.ArgumentParser(
        prog="sl_pipeline.py",
        description="Survival Lab Consolidated High-Performance Workflow Pipeline (P28)",
        parents=[common],
    )
    ap.add_argument("--self-test", action="store_true", default=False, help="Run fast (<1s) pipeline self-test")

    sub = ap.add_subparsers(dest="subcommand")

    p_bake = sub.add_parser("bake", parents=[common], help="Incremental BLAKE3 check + art_baker + 9-dim UE Fab audit")
    p_bake.add_argument("--fortran", action="store_true", default=False, help="Include optional Fortran 2018 GI bridge check")
    p_bake.add_argument("--manifest", type=Path, default=Path("local/evidence/qa/bake_blake3_manifest.json"))
    p_bake.add_argument("--fab-out", type=Path, default=Path("local/evidence/qa/fab_asset_scorecard.json"))

    p_ver = sub.add_parser("verify", parents=[common], help="Auto-routed parallel fmt/clippy + Tier 0/1/2 verification")
    p_ver.add_argument("--tier", type=int, choices=(0, 1, 2), default=0)
    p_ver.add_argument("--workers", type=int, default=None, help="Override auto-scaled build/rayon workers")
    p_ver.add_argument("--out-dir", type=Path, default=Path("local/evidence/qa"))

    p_bench = sub.add_parser("bench", parents=[common], help="Release polyglot/SIMD/TN/TimingWheel benchmarks + regression floors")
    p_bench.add_argument("--workers", type=int, default=None)
    p_bench.add_argument("--out-dir", type=Path, default=Path("local/evidence/qa"))

    p_cap = sub.add_parser("capture", parents=[common], help="Native sandbox.exe Plate B/courtyard 30 fps MP4 + ffprobe/0-black audit")
    p_cap.add_argument("--out-dir", type=Path, default=Path("local/evidence/qa/capture"))
    p_cap.add_argument("--seed", type=int, default=573114)
    p_cap.add_argument("--duration-s", type=int, default=8)
    p_cap.add_argument("--fps", type=int, choices=(15, 30), default=30)

    p_qa = sub.add_parser("qa", parents=[common], help="Execute Tiers 0..N and write unified qa_report.json + qa_scorecard.html")
    p_qa.add_argument("--tier", type=int, choices=(0, 1, 2, 3), default=0)
    p_qa.add_argument("--workers", type=int, default=None)
    p_qa.add_argument("--out-dir", type=Path, default=Path("local/evidence/qa"))
    p_qa.add_argument("--seed", type=int, default=573114)

    clean = sub.add_parser("cleanup", parents=[common], help="Reap abandoned sandbox writes and report disk space")
    clean.add_argument("--windows-caches", action="store_true",
                       help="Also check 14-day-old NVIDIA DX cache and wct*.tmp files in LocalAppData")

    return ap


# ---------------------------------------------------------------------------
# Fast (< 1 s) self-test mode
# ---------------------------------------------------------------------------

def run_self_test() -> int:
    t0 = time.perf_counter()

    # 1. Official BLAKE3 test vectors (spec test_vectors.json: len 0, 3, 1024, 1025)
    assert blake3_bytes(b"") == "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262", "BLAKE3 empty vector mismatch"
    v3 = bytes(i % 251 for i in range(3))
    assert blake3_bytes(v3) == "e1be4d7a8ab5560aa4199eea339849ba8e293d55ca0a81006726d184519e647f", "BLAKE3 3B vector mismatch"
    v1024 = bytes(i % 251 for i in range(1024))
    assert blake3_bytes(v1024) == "42214739f095a406f3fc83deb889744ac00df831c10daa55189b5d121c855af7", "BLAKE3 1024B vector mismatch"
    v1025 = bytes(i % 251 for i in range(1025))
    assert blake3_bytes(v1025) == "d00278ae47eb27b34faecf67b4fe263f82d5412916c1ffd97c8cb7fb814b8444", "BLAKE3 1025B multi-chunk vector mismatch"
    # Streaming vs one-shot parity across arbitrary split sizes
    h = Blake3Hasher()
    h.update(v1025[:17]).update(v1025[17:500]).update(v1025[500:])
    assert h.hexdigest() == blake3_bytes(v1025), "BLAKE3 streaming parity mismatch"

    # 2. CLI parsing for all 6 subcommands + --dry-run / --plan-only
    ap = build_arg_parser()
    for argv, exp_sub, exp_dry in (
        (["bake", "--fortran", "--dry-run"], "bake", True),
        (["verify", "--tier", "2", "--workers", "16", "--plan-only"], "verify", True),
        (["bench", "--dry-run"], "bench", True),
        (["capture", "--out-dir", "tmp_cap", "--plan-only"], "capture", True),
        (["qa", "--tier", "3", "--out-dir", "tmp_qa", "--dry-run"], "qa", True),
        (["cleanup", "--dry-run"], "cleanup", True),
    ):
        ns = ap.parse_args(argv)
        assert ns.subcommand == exp_sub, f"parsed {ns.subcommand} != {exp_sub}"
        assert ns.dry_run == exp_dry, f"dry_run mismatch for {argv}"

    # 3. Incremental BLAKE3 manifest hit/miss + metric/floor checks + JSON/HTML report generation
    with tempfile.TemporaryDirectory(prefix="sl_pipeline_selftest_") as td:
        tmp = Path(td)
        src_dir = tmp / "assets"
        src_dir.mkdir(parents=True)
        f1 = src_dir / "shader.wesl"
        f2 = src_dir / "catalog.json"
        f1.write_text("fn main() {}\n", encoding="utf-8")
        f2.write_text('{"schema_version": 1}\n', encoding="utf-8")

        m1 = compute_bake_manifest(tmp, extra_roots=[src_dir])
        m2 = compute_bake_manifest(tmp, extra_roots=[src_dir])
        d_hit = diff_bake_manifests(m1, m2)
        assert d_hit["cache_hit"] is True and d_hit["changed_count"] == 0

        f1.write_text("fn main() { /* v2 */ }\n", encoding="utf-8")
        m3 = compute_bake_manifest(tmp, extra_roots=[src_dir])
        d_miss = diff_bake_manifests(m1, m3)
        assert d_miss["cache_hit"] is False and d_miss["changed_count"] == 1

        # Metric parser & regression floor evaluation (both passing and failing probe)
        sample_out = (
            "QA_T2_METRIC name=acoustics_simd_64x64_us value=0.88 unit=us pass=true\n"
            "QA_T2_METRIC name=slisp_policy_102k_us value=22.0 unit=us pass=true\n"
            "QA_T2_METRIC name=hybrid_ring_ttn_420_kb value=114.95 unit=KB pass=true\n"
            "QA_T1_METRIC name=slgi01_amortized_fmas value=6 unit=fma pass=true\n"
        )
        parsed_metrics = parse_qa_metrics(sample_out)
        assert len(parsed_metrics) == 4
        floor_ok = evaluate_regression_floors(parsed_metrics)
        assert floor_ok["ok"] is True and floor_ok["checked"] == 4

        bad_metrics = parse_qa_metrics("QA_T2_METRIC name=acoustics_simd_64x64_us value=42.5 unit=us pass=true\n")
        floor_bad = evaluate_regression_floors(bad_metrics)
        assert floor_bad["ok"] is False and floor_bad["failed_count"] == 1

        # Unified JSON + standalone HTML scorecard generation
        out_dir = tmp / "qa_out"
        sample_report = {
            "schema_version": 1,
            "command": "qa --tier 2 --self-test",
            "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "tier": 2,
            "dry_run": False,
            "ok": True,
            "environment": detect_hardware_parallelism(16) | {"cargo_target_dir": "E:\\Dev\\sl_target"},
            "fab_summary": {
                "glb_count": 613,
                "dimensions": {
                    "FAB-TIER": {"pass": 613, "warn": 0, "fail": 0, "summary": "Low/Medium/High classified"},
                    "FAB-PBR": {"pass": 613, "warn": 0, "fail": 0, "summary": "41 OpenPBR families"},
                },
            },
            "metrics": parsed_metrics,
            "regression_floors": floor_ok,
            "steps": [
                asdict(
                    StepResult(
                        step_id="t0.art_baker",
                        tier=0,
                        name="art_baker tests",
                        cmd=["cargo", "test", "-p", "art_baker"],
                        status="pass",
                        exit_code=0,
                        duration_s=0.42,
                        metrics=parsed_metrics,
                    )
                )
            ],
        }
        jpath, hpath = write_unified_qa_artifacts(out_dir, sample_report)
        assert jpath.is_file() and hpath.is_file()
        loaded = json.loads(jpath.read_text(encoding="utf-8"))
        assert loaded["ok"] is True and len(loaded["metrics"]) == 4
        html_text = hpath.read_text(encoding="utf-8")
        assert "<!DOCTYPE html>" in html_text and "Survival Lab" in html_text and "FAB-PBR" in html_text
        assert "http://" not in html_text and "https://" not in html_text, "HTML scorecard must be standalone"

    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    print(
        f"SL_PIPELINE_SELF_TEST ok=True blake3_vectors=4 cli_subcommands=6 "
        f"manifest_cache=OK floors=OK html_standalone=OK elapsed_ms={elapsed_ms:.1f}"
    )
    return 0


# ---------------------------------------------------------------------------
# Main CLI dispatch
# ---------------------------------------------------------------------------

def _load_fab_summary(fab_path: Path) -> dict[str, Any] | None:
    if not fab_path.is_file():
        return None
    try:
        doc = json.loads(fab_path.read_text(encoding="utf-8"))
        return {
            "glb_count": doc.get("glb_count", 0),
            "ok": doc.get("ok", False),
            "tier_counts": doc.get("tier_counts", {}),
            "dimensions": doc.get("dimensions", {}),
        }
    except Exception:
        return None


def main(argv: list[str] | None = None) -> int:
    ap = build_arg_parser()
    args = ap.parse_args(argv)

    if args.self_test:
        return run_self_test()

    if not args.subcommand:
        ap.print_help()
        return 0

    repo = (args.repo or Path(__file__).resolve().parent.parent).resolve()
    dry_run = bool(args.dry_run)
    python_exe = sys.executable or "python"
    workers = getattr(args, "workers", None)
    if args.subcommand == "cleanup":
        local = os.environ.get("LOCALAPPDATA") if args.windows_caches and os.name == "nt" else None
        res = run_cleanup(repo, dry_run=dry_run, windows_local=Path(local) if local else None)
        print(json.dumps(res, indent=2))
        return 0 if res["ok"] else 1

    env, env_meta = resolve_build_env(repo, workers_override=workers, create_dirs=not dry_run)
    steps: list[StepSpec] = []
    manifest_diff: dict[str, Any] | None = None
    manifest_current: dict[str, Any] | None = None
    manifest_path: Path | None = None
    fab_out: Path | None = None
    capture_mp4: Path | None = None
    out_dir = Path("local/evidence/qa")
    tier = int(getattr(args, "tier", 0))

    if args.subcommand == "bake":
        manifest_path = (repo / args.manifest) if not args.manifest.is_absolute() else args.manifest
        fab_out = (repo / args.fab_out) if not args.fab_out.is_absolute() else args.fab_out
        out_dir = fab_out.parent
        prior = json.loads(manifest_path.read_text(encoding="utf-8")) if manifest_path.is_file() else None
        manifest_current = compute_bake_manifest(repo)
        manifest_diff = diff_bake_manifests(prior, manifest_current)
        steps = build_bake_steps(python_exe=python_exe, fab_out=fab_out, fortran=bool(args.fortran))

    elif args.subcommand == "verify":
        out_dir = (repo / args.out_dir) if not args.out_dir.is_absolute() else args.out_dir
        fab_out = out_dir / "fab_asset_scorecard.json"
        steps = build_verify_steps(tier=tier, python_exe=python_exe, fab_out=fab_out)

    elif args.subcommand == "bench":
        tier = 2
        out_dir = (repo / args.out_dir) if not args.out_dir.is_absolute() else args.out_dir
        steps = build_bench_steps()

    elif args.subcommand == "capture":
        tier = 3
        out_dir = (repo / args.out_dir) if not args.out_dir.is_absolute() else args.out_dir
        steps, capture_mp4 = build_capture_steps(
            out_dir=out_dir, seed=int(args.seed), duration_s=int(args.duration_s), fps=int(args.fps)
        )

    elif args.subcommand == "qa":
        out_dir = (repo / args.out_dir) if not args.out_dir.is_absolute() else args.out_dir
        fab_out = out_dir / "fab_asset_scorecard.json"
        steps = build_verify_steps(tier=min(tier, 2), python_exe=python_exe, fab_out=fab_out)
        if tier >= 3:
            cap_steps, capture_mp4 = build_capture_steps(
                out_dir=out_dir / "capture", seed=int(args.seed), duration_s=8, fps=30
            )
            steps.extend(cap_steps)

    results: list[StepResult] = []
    all_metrics: list[dict[str, Any]] = []
    for spec in steps:
        res = run_step(spec, repo=repo, env=env, dry_run=dry_run)
        results.append(res)
        all_metrics.extend(res.metrics)
        print(
            f"[{res.status.upper():7s}] T{res.tier} {res.step_id} ({res.duration_s:.2f}s) - {res.name}"
            + (f" [{res.note}]" if res.note else "")
        )
        if res.status == "fail" and res.stderr_tail:
            print(f"  stderr tail: {res.stderr_tail.splitlines()[-1]}")

    capture_audit: dict[str, Any] | None = None
    if capture_mp4 is not None and not dry_run:
        capture_audit = audit_mp4_ffprobe_and_black_frames(capture_mp4)
        out_dir.mkdir(parents=True, exist_ok=True)
        (out_dir / "capture_audit.json").write_text(
            json.dumps(capture_audit, indent=2) + "\n", encoding="utf-8"
        )

    floors = evaluate_regression_floors(all_metrics)
    steps_ok = all(r.status in ("pass", "skip", "planned") for r in results)
    capture_ok = True if capture_audit is None else bool(capture_audit.get("ok", False))
    overall_ok = steps_ok and floors["ok"] and capture_ok

    if args.subcommand == "bake" and overall_ok and not dry_run and manifest_path and manifest_current:
        manifest_path.parent.mkdir(parents=True, exist_ok=True)
        manifest_path.write_text(json.dumps(manifest_current, indent=2) + "\n", encoding="utf-8")

    fab_summary = _load_fab_summary(fab_out) if (fab_out and not dry_run) else None

    report: dict[str, Any] = {
        "schema_version": 1,
        "command": f"sl_pipeline.py {args.subcommand}",
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "repo": str(repo),
        "tier": tier,
        "dry_run": dry_run,
        "ok": overall_ok,
        "environment": env_meta,
        "bake_manifest_diff": manifest_diff,
        "fab_summary": fab_summary,
        "capture_audit": capture_audit,
        "metrics": all_metrics,
        "regression_floors": floors,
        "steps": [asdict(r) for r in results],
    }

    if args.subcommand in ("qa", "bench") and not dry_run:
        jpath, hpath = write_unified_qa_artifacts(out_dir, report)
        print(f"QA_ARTIFACTS json={jpath} html={hpath}")
    elif dry_run:
        print(json.dumps(report, indent=2))
    else:
        print(
            f"SL_PIPELINE command={args.subcommand} ok={overall_ok} "
            f"steps={len(results)} metrics={len(all_metrics)} target={env_meta['cargo_target_dir']}"
        )

    return 0 if overall_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
