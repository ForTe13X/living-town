"""Run one non-interactive pipeline command and own its descendants.

Each command gets a fresh Windows job or POSIX process group. In particular,
the scope never comes from matching a process name or searching a PID file.
"""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def _windows_job(pid: int):
    """Assign a waiting launcher to a private, non-inheritable job."""
    import ctypes as c
    from ctypes import wintypes as w

    class BasicLimits(c.Structure):
        _fields_ = [
            ("process_time", c.c_int64),
            ("job_time", c.c_int64),
            ("flags", w.DWORD),
            ("min_working_set", c.c_size_t),
            ("max_working_set", c.c_size_t),
            ("active_processes", w.DWORD),
            ("affinity", c.c_size_t),
            ("priority_class", w.DWORD),
            ("scheduling_class", w.DWORD),
        ]

    class ExtendedLimits(c.Structure):
        _fields_ = [
            ("basic", BasicLimits),
            ("io_counters", c.c_uint64 * 6),
            ("memory_limits_and_peaks", c.c_size_t * 4),
        ]

    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.CreateJobObjectW.argtypes = [w.LPVOID, w.LPCWSTR]
    kernel.CreateJobObjectW.restype = w.HANDLE
    kernel.SetInformationJobObject.argtypes = [w.HANDLE, c.c_int, w.LPVOID, w.DWORD]
    kernel.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
    kernel.OpenProcess.restype = w.HANDLE
    kernel.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
    kernel.CloseHandle.argtypes = [w.HANDLE]

    job = kernel.CreateJobObjectW(None, None)
    if not job:
        raise c.WinError(c.get_last_error())
    try:
        limits = ExtendedLimits()
        limits.basic.flags = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        if not kernel.SetInformationJobObject(
            job, 9, c.byref(limits), c.sizeof(limits)
        ):
            raise c.WinError(c.get_last_error())
        handle = kernel.OpenProcess(
            0x0100 | 0x0001, False, pid
        )  # SET_QUOTA | TERMINATE
        if not handle:
            raise c.WinError(c.get_last_error())
        try:
            if not kernel.AssignProcessToJobObject(job, handle):
                raise c.WinError(c.get_last_error())
        finally:
            kernel.CloseHandle(handle)
        yield
    finally:
        kernel.CloseHandle(job)


# Do not allow a fast Cargo or capture process to spawn before assignment.
# EOF also stops this launcher if the controller disappears before assignment.
_LAUNCH = """
import subprocess, sys
if sys.stdin.buffer.read(1) != b'1':
    sys.exit(125)
try:
    sys.exit(subprocess.call(sys.argv[1:], stdin=subprocess.DEVNULL))
except FileNotFoundError as exc:
    print(f'executable not found: {exc}', file=sys.stderr)
    sys.exit(127)
"""


def _wait(command: list[str], timeout: float, **options) -> int:
    if os.name == "nt":
        cmd = [sys.executable, "-IS", "-c", _LAUNCH, *command]
        proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, **options)
        try:
            with _windows_job(proc.pid):
                with proc.stdin as gate:
                    gate.write(b"1")
                return proc.wait(timeout=timeout)
        finally:
            # Also handles a failure to create the job before opening the gate.
            proc.stdin.close()
            proc.wait()
    proc = subprocess.Popen(
        command, start_new_session=True, stdin=subprocess.DEVNULL, **options
    )
    try:
        return proc.wait(timeout=timeout)
    finally:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        finally:
            proc.wait()


def run_command(
    command: list[str],
    *,
    timeout: float,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
    transcript: Path | None = None,
) -> subprocess.CompletedProcess[str]:
    """Wait for the leader without waiting for a descendant to close a pipe."""

    def read(stream) -> str:
        stream.seek(0)
        return stream.read().decode("utf-8", "replace").replace("\r\n", "\n")

    scratch = env.get("TMP") if env else None
    with (
        (
            transcript.open("w+b")
            if transcript
            else tempfile.TemporaryFile(dir=scratch)
        ) as stdout,
        tempfile.TemporaryFile(dir=scratch) as stderr,
    ):
        try:
            code = _wait(
                command,
                timeout,
                stdout=stdout,
                stderr=subprocess.STDOUT if transcript else stderr,
                cwd=cwd,
                env=env,
            )
        except subprocess.TimeoutExpired as exc:
            raise subprocess.TimeoutExpired(
                command, timeout, output=read(stdout), stderr=read(stderr)
            ) from exc
        return subprocess.CompletedProcess(command, code, read(stdout), read(stderr))
