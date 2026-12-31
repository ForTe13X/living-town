"""Run one non-interactive pipeline command and own its descendants.

Each command gets a fresh Windows job or POSIX process group. In particular,
the scope never comes from matching a process name or searching a PID file.
"""

from __future__ import annotations

import subprocess
import tempfile
from pathlib import Path

if __package__:
    from .common.proc_guard import wait_owned
else:
    from common.proc_guard import wait_owned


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
            code = wait_owned(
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
