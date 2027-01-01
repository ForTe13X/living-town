"""Exercise the live deleter inside an isolated, disposable sandbox."""
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest

import sl_pipeline
from common.proc_guard import BoundedProcess


class CleanupTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.repo = self.root / "repo"

    def fixture(self, relative, *, days=21):
        path = self.repo / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"test")
        stamp = time.time() - days * 86400
        os.utime(path, (stamp, stamp))
        return path

    def test_live_owner_fresh_parts_saves_and_other_worktrees_survive(self):
        with BoundedProcess([sys.executable, "-c", "pass"], timeout_s=15) as writer:
            self.assertEqual(writer.wait(), 0)
        self.assertTrue(sl_pipeline._owner_exited(writer.pid))
        self.assertFalse(sl_pipeline._owner_exited(os.getpid()))
        movie = f".movie-{writer.pid}-123.partial.mp4"
        targets = [
            self.fixture(f"local/run/{movie}"),
            self.fixture(f"local/evidence/visits/2026/morning/{movie}"),
            self.fixture(f"local/cache/region-42-v400-f1234abcd-legacy.bin.tmp.{writer.pid}.7"),
            self.fixture(f"local/cache/atlas-42-v400.bin.tmp.{writer.pid}.1.0123abcd"),
            self.fixture(f"local/cache/region-7-v215-archive-f00000002-legacy.bin.tmp.{writer.pid}.11"),
            self.fixture(f"local/cache/region-8-v212-archive.bin.tmp.{writer.pid}.12.0abcdef0"),
            self.fixture(f"local/cache/region-42-v215-archive-f3f9403496b304e91-legacy.bin.tmp.{writer.pid}.12"),
            self.fixture(f"local/cache/atlas-42-v300-fe68c9caea6975ff4.bin.tmp.{writer.pid}.1"),
            self.fixture("sl_afterlight_radiosity.mod"),
            self.fixture("local/tmp/scratch.tmp"),
        ]
        keep = [
            self.fixture(f"local/run/.movie-{os.getpid()}-123.partial.mp4"),
            self.fixture(f"local/new/{movie}", days=0),
            self.fixture(f".worktrees/other/local/{movie}"),
            self.fixture(f"local/run/.worktrees/other/{movie}"),
            self.fixture(f"local/archive/.git/objects/{movie}"),
            self.fixture("local/run/completed.mp4"),
            self.fixture("local/run/user.partial.mp4"),
            self.fixture("local/cache/region-42-v400.bin"),
            self.fixture("local/cache/region-7-v215-archive-legacy.bin"),
            self.fixture(f"local/cache/region-7-v215-archive.bin.tmp.{os.getpid()}.1"),
            self.fixture(f"local/cache/atlas-7-v215-archive.bin.tmp.{writer.pid}.1"),
            self.fixture(f"local/cache/region-42-v400-fabc.bin.tmp.{writer.pid}.1"),
            self.fixture("local/tmp/save.json"),
            self.fixture("local/tmp/folder/model.glb"),
            self.fixture("assets/user.mod"),
            self.fixture("local/sandbox/.save.tmp.999.123"),
        ]
        preview = sl_pipeline.run_cleanup(self.repo, dry_run=True)
        self.assertEqual(preview["candidate_count"], len(targets))
        self.assertEqual(preview["removed_count"], 0)
        self.assertEqual(preview["removed"], [])
        self.assertEqual({f["path"] for f in preview["preview"]}, set(map(str, targets)))
        self.assertEqual(preview["candidate_bytes"], len(targets) * 4)
        self.assertEqual(preview["reclaimed_mib"], 0)
        self.assertTrue(all(p.exists() for p in targets))
        result = sl_pipeline.run_cleanup(self.repo, dry_run=False)
        self.assertEqual(set(result["removed"]), set(map(str, targets)))
        self.assertTrue(all(not p.exists() for p in targets))
        self.assertTrue(all(p.read_bytes() == b"test" for p in keep))
        self.assertEqual(sl_pipeline.run_cleanup(self.repo, dry_run=False)["removed_count"], 0)

    def test_system_cache_is_narrowly_scoped_and_opt_in(self):
        cache = self.root / "Local"
        stale = self.fixture(cache / "NVIDIA/DXCache/abcdef1234567890.nvph")
        recent = self.fixture(cache / "Temp/wct8AB.tmp", days=1)
        user = self.fixture(cache / "Temp/readme.tmp")
        sl_pipeline.run_cleanup(self.repo, dry_run=False)
        self.assertTrue(stale.exists())
        sl_pipeline.run_cleanup(self.repo, dry_run=False, windows_local=cache)
        self.assertFalse(stale.exists())
        self.assertTrue(recent.exists() and user.exists())

    def test_no_indirect_deletes(self):
        outside = self.fixture(self.root / "external/preserve")
        staged = self.fixture(self.root / "external/.movie-8842-1234.partial.mp4")
        temp = self.repo / "local/tmp"
        temp.mkdir(parents=True)
        linked = temp / "alias.tmp"
        os.link(outside, linked)
        try:
            (temp / "shortcut.tmp").symlink_to(outside)
            (self.repo / "local/redirect").symlink_to(outside.parent, target_is_directory=True)
            (temp / "self").symlink_to(temp / "self", target_is_directory=True)
        except OSError:
            pass  # Some Windows accounts cannot create symlinks.
        self.assertEqual(sl_pipeline.run_cleanup(self.repo, dry_run=False)["removed_count"], 0)
        self.assertTrue(linked.exists() and outside.exists() and staged.exists())


if __name__ == "__main__":
    unittest.main()
