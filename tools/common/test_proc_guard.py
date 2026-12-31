"""Unit tests for tools/common/proc_guard.py."""

import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
import unittest

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))

from common.proc_guard import BoundedProcess, bounded_workers, run_bounded


def _pid_alive(pid: int) -> bool:
    if pid <= 0:
        return False
    if os.name == "nt":
        import ctypes

        SYNCHRONIZE = 0x00100000
        PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
        WAIT_TIMEOUT = 0x00000102
        STILL_ACTIVE = 259
        kernel32 = ctypes.windll.kernel32
        handle = kernel32.OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
        if not handle:
            return False
        try:
            wait = kernel32.WaitForSingleObject(handle, 0)
            if wait != WAIT_TIMEOUT:
                return False
            code = ctypes.c_ulong(0)
            if kernel32.GetExitCodeProcess(handle, ctypes.byref(code)):
                return code.value == STILL_ACTIVE
            return True
        finally:
            kernel32.CloseHandle(handle)
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True


class ProcGuardTest(unittest.TestCase):
    def test_bounded_workers_validation_and_cap(self):
        for bad in (0, -1, -100, True, False, 1.5):
            with self.assertRaises(ValueError):
                bounded_workers(bad)
        self.assertGreaterEqual(bounded_workers(1), 1)
        self.assertLessEqual(bounded_workers(999, max_cap=8), 8)
        self.assertEqual(bounded_workers(5, max_cap=3), min(3, os.cpu_count() or 4))

    def test_timeout_validation(self):
        for bad in (0, -1, float("nan"), float("inf"), float("-inf"), None, True):
            with self.assertRaises(ValueError):
                run_bounded([sys.executable, "-c", "pass"], timeout_s=bad)

    def test_run_bounded_success_and_input(self):
        res = run_bounded(
            [sys.executable, "-IS", "-c", "import sys; print(sys.stdin.read().strip().upper())"],
            input="hello",
            text=True,
            capture_output=True,
            check=True,
            timeout_s=10,
        )
        self.assertEqual(res.stdout.strip(), "HELLO")

    def test_timeout_kills_entire_process_tree_without_lingering_children(self):
        with TemporaryDirectory() as tmp:
            pid_file = Path(tmp) / "pids.txt"
            child_script = (
                "import os, pathlib, subprocess, sys, time\n"
                "p = subprocess.Popen([sys.executable, '-IS', '-c', 'import time; time.sleep(60)'])\n"
                "pathlib.Path(sys.argv[1]).write_text(f'{os.getpid()},{p.pid}', encoding='utf-8')\n"
                "time.sleep(60)\n"
            )
            with self.assertRaises(subprocess.TimeoutExpired):
                run_bounded(
                    [sys.executable, "-IS", "-c", child_script, str(pid_file)],
                    timeout_s=1.0,
                    capture_output=True,
                )
            # Wait briefly for pid_file if child wrote just before timeout, then verify both PIDs dead.
            deadline = time.monotonic() + 2.0
            while not pid_file.exists() and time.monotonic() < deadline:
                time.sleep(0.05)
            self.assertTrue(pid_file.exists(), "child failed to record PIDs before timeout")
            parent_pid, child_pid = (int(x) for x in pid_file.read_text(encoding="utf-8").split(","))
            time.sleep(0.2)
            self.assertFalse(_pid_alive(parent_pid), f"parent PID {parent_pid} still alive")
            self.assertFalse(_pid_alive(child_pid), f"grandchild PID {child_pid} still alive")

    def test_bounded_process_kills_tree_on_exception_and_timeout(self):
        with TemporaryDirectory() as tmp:
            pid_file = Path(tmp) / "stream_pids.txt"
            script = (
                "import os, pathlib, subprocess, sys, time\n"
                "p = subprocess.Popen([sys.executable, '-IS', '-c', 'import time; time.sleep(60)'])\n"
                "pathlib.Path(sys.argv[1]).write_text(f'{os.getpid()},{p.pid}', encoding='utf-8')\n"
                "print('ready', flush=True)\n"
                "time.sleep(60)\n"
            )
            with self.assertRaises(RuntimeError):
                with BoundedProcess(
                    [sys.executable, "-IS", "-c", script, str(pid_file)],
                    timeout_s=10.0,
                    stdout=subprocess.PIPE,
                ) as proc:
                    line = proc.stdout.readline()
                    self.assertEqual(line.strip(), b"ready")
                    raise RuntimeError("abort stream")
            parent_pid, child_pid = (int(x) for x in pid_file.read_text(encoding="utf-8").split(","))
            time.sleep(0.2)
            self.assertFalse(_pid_alive(parent_pid), f"parent PID {parent_pid} still alive")
            self.assertFalse(_pid_alive(child_pid), f"grandchild PID {child_pid} still alive")


if __name__ == "__main__":
    unittest.main()
