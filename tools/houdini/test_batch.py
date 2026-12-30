"""Exercise incremental work with the distributable kit, without a license."""

import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import batch
import workshop
from fittings import catalogue


class BatchTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.executable = Path(sys.executable)
        cls.drawings = catalogue()
        cls.keys = batch.recipe_keys(cls.drawings, cls.executable)
        cls.kit = batch.KIT.read_bytes()
        cls.entry = batch.cache_bytes(cls.keys, cls.kit)

    def test_deleted_reordered_and_edited_parts_preserve_binary_partitions(self):
        with tempfile.TemporaryDirectory() as tmp:
            cache = Path(tmp) / "kit.cache"
            cache.write_bytes(self.entry)
            complete, reused = batch.read_cache(cache, self.keys)
            self.assertEqual(complete, self.kit)
            self.assertFalse(reused)
            _, parts = batch.read_cache(cache, dict(reversed(self.keys.items())))
            self.assertEqual(workshop.compile_kit(self.drawings, parts), self.kit)
            changed = catalogue()
            removed = changed.pop(0)
            moving = next(d for d in changed if d.slide)
            moving.slide[-1].parts[0].edge += 1
            contact = next(d for d in changed if d.contact)
            contact.contact = None
            current = batch.recipe_keys(changed, self.executable)
            complete, reusable = batch.read_cache(cache, current)
            self.assertIsNone(complete)
            self.assertEqual(
                set(self.keys) - set(reusable),
                {removed.name, moving.name, contact.name},
            )

    def test_partial_or_modified_cache_is_a_miss(self):
        with tempfile.TemporaryDirectory() as tmp:
            cache = Path(tmp) / "kit.cache"
            for data in (
                b"",
                self.entry[:-1],
                self.entry[:100] + b"!" + self.entry[101:],
            ):
                cache.write_bytes(data)
                self.assertEqual(batch.read_cache(cache, self.keys), (None, {}))

    def test_edit_subset_preserves_an_existing_draft_and_rejects_unknown_parts(self):
        with tempfile.TemporaryDirectory() as tmp:
            draft = Path(tmp) / "draft.bin"
            parts = batch.unpack_parts(self.kit)
            chosen, kept = list(parts)[:2]
            other = batch.reuse_others(draft, self.keys, [chosen])
            self.assertEqual(set(other), set(parts) - {chosen})
            self.assertEqual(other[kept], parts[kept])

            info, payload = parts[kept]
            parts[kept] = info, payload[:-1] + bytes([payload[-1] ^ 1])
            draft.write_bytes(batch.pack_parts(parts.values()))
            self.assertEqual(batch.reuse_others(draft, self.keys, [chosen])[kept], parts[kept])
            with self.assertRaisesRegex(ValueError, "Unknown"):
                batch.reuse_others(draft, self.keys, ["typo"])
            with self.assertRaisesRegex(ValueError, "different fitting"):
                batch.reuse_others(draft, {chosen: 0}, [chosen])
            draft.write_bytes(b"")
            with self.assertRaises(ValueError):
                batch.reuse_others(draft, self.keys, [chosen])

    def test_no_launch_for_an_unchanged_kit_and_no_cache_shortcut_for_scenes(self):
        with tempfile.TemporaryDirectory() as tmp:
            cache = Path(tmp) / "kit.cache"
            cache.write_bytes(self.entry)
            out = Path(tmp) / "draft.bin"
            out.write_bytes(self.kit)
            before = out.stat().st_mtime_ns
            with (
                patch.object(batch, "CACHE", cache),
                patch.object(batch, "hython_path", return_value=self.executable),
                patch.object(batch, "run_hython") as launch,
                patch.object(workshop, "IN_HOUDINI", False),
                patch.object(workshop, "catalogue", return_value=self.drawings),
                patch("builtins.print"),
            ):
                argv = ["workshop.py", "--out", str(out)]
                for flags in ([], ["--full", "--dry-run"]):
                    with patch.object(sys, "argv", argv + flags):
                        workshop.main()
                launch.assert_not_called()
                for flags in (
                    ["--full"],
                    ["--verify"],
                    ["--from-scene", "edit.hiplc"],
                    ["--scene", "new.hiplc"],
                    ["--only", self.drawings[0].name],
                ):
                    with patch.object(sys, "argv", argv + flags):
                        workshop.main()
                    launch.assert_called_once_with(
                        self.executable.resolve(), argv[1:] + flags
                    )
                    launch.reset_mock()
            self.assertEqual(out.stat().st_mtime_ns, before)
            self.assertEqual(out.read_bytes(), self.kit)
            with self.assertRaises(SystemExit):
                batch.hython_path(out)


if __name__ == "__main__":
    unittest.main()
