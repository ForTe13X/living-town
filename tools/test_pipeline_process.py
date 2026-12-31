"""Bounded, disposable workers for the QA process supervisor."""

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

import sl_pipeline
from common.proc_guard import BoundedProcess
from pipeline_process import run_command

_SCRIPT = """
import os,subprocess,sys,time
from pathlib import Path
child=subprocess.Popen([sys.executable,"-IS","-c","import time;time.sleep(12)"])
marker = Path(sys.argv[2])
marker.with_suffix(".tmp").write_text(f'{os.getpid()} {child.pid}')
marker.with_suffix(".tmp").rename(marker)
print('worker started',flush=True)
time.sleep(float(sys.argv[1]))
"""


class PipelineProcessTest(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)

    def test_normal_exit_preserves_arguments_environment_and_output(self):
        args = [
            sys.executable,
            "-IS",
            "-c",
            (
                "import os,sys;print(sys.argv[1], os.environ['SL_PROBE']);"
                "sys.stderr.buffer.write(b'bad\\xff\\n');sys.exit(17)"
            ),
            "two words & spaces",
        ]
        result = run_command(
            args, cwd=self.root, env={**os.environ, "SL_PROBE": "worker"}, timeout=15
        )
        self.assertEqual(result.args, args)
        self.assertEqual(result.returncode, 17)
        self.assertEqual(result.stdout, "two words & spaces worker\n")
        self.assertEqual(result.stderr, "bad\ufffd\n")

    def test_missing_command(self):
        spec = sl_pipeline.StepSpec(
            "missing", 0, "missing", [str(self.root / "absent")]
        )
        step = sl_pipeline.run_step(
            spec, repo=self.root, env=dict(os.environ), dry_run=False
        )
        self.assertEqual(step.exit_code, 127)

    def assert_workers_gone(self):
        pids = list(map(int, (self.root / "workers").read_text().split()))
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline and not all(
            map(sl_pipeline._owner_exited, pids)
        ):
            time.sleep(0.05)
        self.assertTrue(all(map(sl_pipeline._owner_exited, pids)), pids)

    @unittest.skipUnless(os.name == "nt", "tests Windows job lifetime")
    def test_controller_exit_releases_workers(self):
        # Only terminate the disposable supervisor we started. It never has
        # an opportunity to clean up in its own finally block.
        supervisor = (
            "from pipeline_process import run_command;import sys;"
            "run_command([sys.executable,'-IS','-c',sys.argv[1],'12',sys.argv[2]],timeout=15)"
        )
        with BoundedProcess(
            # The marker is a rendezvous, never a child's working directory.
            # Shutdown can otherwise race removal of the scratch directory.
            [sys.executable, "-S", "-c", supervisor, _SCRIPT, str(self.root / "workers")],
            env={**os.environ, "PYTHONPATH": str(Path(__file__).resolve().parent)},
            timeout_s=15,
        ) as controller:
            process = controller.proc
            deadline = time.monotonic() + 5
            try:
                while not (self.root / "workers").exists():
                    self.assertIsNone(process.poll())
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(0.05)
            finally:
                if process.poll() is None:
                    process.terminate()
                controller.wait()
            self.assert_workers_gone()

    def check_tree(self, wait):
        # A separate interpreter with the same name must stay alive. Both
        # children have finite lifetimes even if supervision regresses.
        with BoundedProcess(
            [sys.executable, "-IS", "-c", "import time;time.sleep(20)"], timeout_s=22
        ) as peer:
            spec = sl_pipeline.StepSpec(
                "sleep",
                0,
                "sleep",
                [sys.executable, "-IS", "-c", _SCRIPT, str(wait), str(self.root / "workers")],
                timeout_s=3 if wait else 8,
            )
            started = time.monotonic()
            step = sl_pipeline.run_step(
                spec, repo=self.root, env=dict(os.environ), dry_run=False
            )
            self.assertEqual(step.exit_code, 124 if wait else 0, step)
            self.assertIn("worker started", step.stdout_tail)
            self.assertLess(time.monotonic() - started, 7)
            self.assert_workers_gone()
            self.assertIsNone(peer.proc.poll())
            peer.proc.terminate()
            peer.wait()

    def test_timeout_reaps_the_command_and_its_encoder(self):
        self.check_tree(12)

    def test_a_finished_command_cannot_leave_a_worker_holding_its_log(self):
        self.check_tree(0)


if __name__ == "__main__":
    unittest.main()
