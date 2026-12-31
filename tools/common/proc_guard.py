"""Bounded subprocess supervision with finite timeouts and process-tree cleanup."""

from __future__ import annotations

from contextlib import contextmanager
import math
import os
from pathlib import Path
import signal
import subprocess
import sys
import threading
import time
from typing import Mapping, Sequence


DEFAULT_TOOL_TIMEOUT_S = 120.0
DEFAULT_CAPTURE_TIMEOUT_S = 300.0
DEFAULT_MAX_WORKERS = 8

_WINDOWS_CREATE_NEW_PROCESS_GROUP = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0x00000200)
_WINDOWS_CREATE_NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0x08000000)


def bounded_workers(requested: int, max_cap: int = DEFAULT_MAX_WORKERS) -> int:
    """Return a safe worker count bounded by CPU count and max_cap, rejecting <= 0."""
    if isinstance(requested, bool) or not isinstance(requested, int):
        raise ValueError(f"requested workers must be a positive int, got {requested!r}")
    if isinstance(max_cap, bool) or not isinstance(max_cap, int) or max_cap <= 0:
        raise ValueError(f"max_cap must be a positive int, got {max_cap!r}")
    if requested <= 0:
        raise ValueError(f"requested workers must be > 0, got {requested}")
    cpus = os.cpu_count() or 4
    return max(1, min(requested, cpus, max_cap))


def _validate_timeout(timeout_s: float) -> float:
    if isinstance(timeout_s, bool) or not isinstance(timeout_s, (int, float)):
        raise ValueError(f"timeout_s must be a finite positive number, got {timeout_s!r}")
    value = float(timeout_s)
    if not math.isfinite(value) or value <= 0.0:
        raise ValueError(f"timeout_s must be finite and > 0, got {timeout_s!r}")
    return value


def _normalize_cmd(cmd: Sequence[str | os.PathLike[str]]) -> list[str]:
    if isinstance(cmd, (str, bytes, os.PathLike)):
        raise TypeError("cmd must be a sequence of arguments, not a single string or path")
    items = [str(part) for part in cmd]
    if not items:
        raise ValueError("cmd must not be empty")
    return items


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


def _reap(proc: subprocess.Popen) -> None:
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=1)


def wait_owned(
    command: Sequence[str | os.PathLike[str]],
    timeout: float,
    *,
    stdout,
    stderr,
    cwd=None,
    env=None,
) -> int:
    """Wait for a file-backed command, releasing its whole group even on success."""
    timeout = _validate_timeout(timeout)
    command = _normalize_cmd(command)
    if stdout == subprocess.PIPE or stderr == subprocess.PIPE:
        raise ValueError("use run_bounded to communicate with pipes")
    options = dict(stdout=stdout, stderr=stderr, cwd=cwd, env=env)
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
            _reap(proc)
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
            _reap(proc)


def _close_pipes(proc: subprocess.Popen) -> None:
    for stream in (proc.stdin, proc.stdout, proc.stderr):
        if stream is not None:
            try:
                stream.close()
            except OSError:
                pass


def kill_process_tree(proc: subprocess.Popen, reap_timeout_s: float = 5.0) -> None:
    """Terminate a process and all of its descendants, then reap the process."""
    if proc.poll() is None:
        if os.name == "nt":
            try:
                subprocess.run(
                    ["taskkill", "/PID", str(proc.pid), "/T", "/F"],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    creationflags=_WINDOWS_CREATE_NO_WINDOW,
                    timeout=reap_timeout_s,
                    check=False,
                )
            except (OSError, subprocess.SubprocessError):
                pass
            if proc.poll() is None:
                try:
                    proc.kill()
                except OSError:
                    pass
        else:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError, OSError):
                pass
            if proc.poll() is None:
                try:
                    proc.kill()
                except OSError:
                    pass
    _close_pipes(proc)
    try:
        proc.wait(timeout=reap_timeout_s)
    except subprocess.TimeoutExpired:
        try:
            proc.kill()
            proc.wait(timeout=1.0)
        except (OSError, subprocess.SubprocessError):
            pass


def _popen_kwargs(
    *,
    cwd: str | os.PathLike[str] | None = None,
    env: Mapping[str, str] | None = None,
    creationflags: int = 0,
) -> dict:
    kwargs: dict = {}
    if cwd is not None:
        kwargs["cwd"] = str(cwd)
    if env is not None:
        kwargs["env"] = dict(env)
    if os.name == "nt":
        kwargs["creationflags"] = creationflags | _WINDOWS_CREATE_NEW_PROCESS_GROUP
    else:
        kwargs["start_new_session"] = True
    return kwargs


def run_bounded(
    cmd: Sequence[str | os.PathLike[str]],
    *,
    timeout_s: float = DEFAULT_TOOL_TIMEOUT_S,
    cwd: str | os.PathLike[str] | None = None,
    env: Mapping[str, str] | None = None,
    input: str | bytes | None = None,
    check: bool = False,
    capture_output: bool = False,
    stdin=None,
    stdout=None,
    stderr=None,
    text: bool | None = None,
    encoding: str | None = None,
    errors: str | None = None,
    creationflags: int = 0,
) -> subprocess.CompletedProcess:
    """Run a command with an explicit finite timeout and full process-tree cleanup."""
    timeout = _validate_timeout(timeout_s)
    argv = _normalize_cmd(cmd)

    if capture_output:
        if stdout is not None or stderr is not None:
            raise ValueError("stdout and stderr may not be combined with capture_output=True")
        stdout = subprocess.PIPE
        stderr = subprocess.PIPE
    if input is not None:
        if stdin is not None:
            raise ValueError("stdin and input arguments may not both be used")
        stdin = subprocess.PIPE

    kwargs = _popen_kwargs(cwd=cwd, env=env, creationflags=creationflags)
    proc = subprocess.Popen(
        argv,
        stdin=stdin,
        stdout=stdout,
        stderr=stderr,
        text=text,
        encoding=encoding,
        errors=errors,
        **kwargs,
    )
    try:
        out, err = proc.communicate(input=input, timeout=timeout)
    except subprocess.TimeoutExpired as exc:
        kill_process_tree(proc)
        raise subprocess.TimeoutExpired(
            argv,
            timeout,
            output=exc.output,
            stderr=exc.stderr,
        ) from exc
    except BaseException:
        kill_process_tree(proc)
        raise

    if check and proc.returncode != 0:
        raise subprocess.CalledProcessError(proc.returncode, argv, output=out, stderr=err)
    return subprocess.CompletedProcess(argv, proc.returncode, out, err)


class BoundedProcess:
    """Context manager for streaming Popen with finite timeout and tree-kill cleanup."""

    def __init__(
        self,
        cmd: Sequence[str | os.PathLike[str]],
        *,
        timeout_s: float = DEFAULT_TOOL_TIMEOUT_S,
        cwd: str | os.PathLike[str] | None = None,
        env: Mapping[str, str] | None = None,
        stdin=None,
        stdout=None,
        stderr=None,
        text: bool | None = None,
        encoding: str | None = None,
        errors: str | None = None,
        creationflags: int = 0,
    ) -> None:
        self.timeout_s = _validate_timeout(timeout_s)
        self.argv = _normalize_cmd(cmd)
        self._kwargs = _popen_kwargs(cwd=cwd, env=env, creationflags=creationflags)
        self._stdin = stdin
        self._stdout = stdout
        self._stderr = stderr
        self._text = text
        self._encoding = encoding
        self._errors = errors
        self.proc: subprocess.Popen | None = None
        self._timer: threading.Timer | None = None
        self._timed_out = False
        self._deadline = 0.0

    def _on_timeout(self) -> None:
        self._timed_out = True
        if self.proc is not None:
            kill_process_tree(self.proc)

    def __enter__(self) -> "BoundedProcess":
        self.proc = subprocess.Popen(
            self.argv,
            stdin=self._stdin,
            stdout=self._stdout,
            stderr=self._stderr,
            text=self._text,
            encoding=self._encoding,
            errors=self._errors,
            **self._kwargs,
        )
        self._deadline = time.monotonic() + self.timeout_s
        self._timer = threading.Timer(self.timeout_s, self._on_timeout)
        self._timer.daemon = True
        self._timer.start()
        return self

    @property
    def stdout(self):
        assert self.proc is not None
        return self.proc.stdout

    @property
    def stderr(self):
        assert self.proc is not None
        return self.proc.stderr

    @property
    def stdin(self):
        assert self.proc is not None
        return self.proc.stdin

    @property
    def pid(self) -> int:
        assert self.proc is not None
        return self.proc.pid

    def wait(self) -> int:
        assert self.proc is not None
        remaining = max(0.01, self._deadline - time.monotonic())
        try:
            rc = self.proc.wait(timeout=remaining)
        except subprocess.TimeoutExpired as exc:
            self._timed_out = True
            kill_process_tree(self.proc)
            raise subprocess.TimeoutExpired(self.argv, self.timeout_s) from exc
        if self._timed_out:
            raise subprocess.TimeoutExpired(self.argv, self.timeout_s)
        return rc

    def __exit__(self, exc_type, exc, tb) -> None:
        if self._timer is not None:
            self._timer.cancel()
        if self.proc is not None:
            if exc_type is not None or self.proc.poll() is None:
                kill_process_tree(self.proc)
            else:
                _close_pipes(self.proc)
                self.proc.wait()
        if self._timed_out and exc_type is None:
            raise subprocess.TimeoutExpired(self.argv, self.timeout_s)
