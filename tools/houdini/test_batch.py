"""Exercise incremental work with the distributable kit, without a license."""

import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import batch
import gauges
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

    def test_live_validation_rechecks_edits_and_remembers_only_successes(self):
        session = workshop.ValidationSession()
        drawings = [d for d in catalogue() if d.name in ("market", "basin")]
        full = batch.unpack_parts(self.kit)
        parts = {d.name: full[d.name] for d in drawings}
        kit = batch.pack_parts(parts.values())
        count = session.validate(kit, drawings)
        with patch("gauges.inspect_lights") as inspect:
            self.assertEqual(session.validate(kit, drawings), count)
            inspect.assert_not_called()

        name = "market"
        info, mesh = parts[name]
        # The first vertex's exposure byte is below the allowed range.
        light = batch.VERTEX.size - 1
        parts[name] = info, mesh[:light] + b"\0" + mesh[light + 1 :]
        damaged = batch.pack_parts(parts.values())
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, "Bad corner"):
                session.validate(damaged, drawings)

        parts[name] = dict(info, controls=[[0, 0, 0]]), mesh
        with self.assertRaises(ValueError):
            session.validate(batch.pack_parts(parts.values()), drawings)
        # Catalogue-only changes must invalidate geometric checks too.
        drawing = next(d for d in drawings if d.name == name)
        drawing.contact = None if drawing.contact else ("unexpected", 0, 0, 0, 0)
        with self.assertRaisesRegex(ValueError, "Contact count"):
            session.validate(kit, drawings)

    def test_live_bed_rechecks_the_whole_sweep_when_one_contact_moves(self):
        session = gauges.ValidationSession()
        full = batch.unpack_parts(self.kit)
        names = {"daybed", "bed_sled", "bed_leaf"}
        drawings = [d for d in self.drawings if d.name in names]
        parts = {d.name: full[d.name] for d in drawings}
        ready = batch.pack_parts(parts.values())
        count = session.validate(ready, drawings)
        with patch("gauges.inspect_trundle", wraps=gauges.inspect_trundle) as sweep:
            self.assertEqual(session.validate(ready, drawings), count)
            sweep.assert_not_called()
            parts["bed_leaf"][0]["contact"][4] = 1
            with self.assertRaisesRegex(ValueError, "trundle travel"):
                session.validate(batch.pack_parts(parts.values()), drawings)
            self.assertEqual(set(sweep.call_args.args[0]), names)
            self.assertEqual(session.validate(ready, drawings), count)
            sweep.assert_called_once()

    def test_invalid_counts_indices_and_duplicates_are_rejected_before_use(self):
        first = self.drawings[0]
        info, mesh = batch.unpack_parts(self.kit)[first.name]
        for bad in (True, -1, 0, 65536, 0.5):
            with self.subTest(count=bad), self.assertRaisesRegex(ValueError, "counts"):
                batch.unpack_parts(batch.pack_parts([(dict(info, vertices=bad), mesh)]))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            batch.unpack_parts(batch.pack_parts([(info, mesh)] * 2))
        pos = info["vertices"] * batch.VERTEX.size
        broken = mesh[:pos] + b"\xff\xff" + mesh[pos + 2 :]
        with self.assertRaisesRegex(ValueError, "Unknown vertex"):
            gauges.validate(batch.pack_parts([(info, broken)]), [first])

    def test_incomplete_scene_identifies_the_required_output_before_publication(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(workshop, "IN_HOUDINI", True),
            patch.object(workshop, "hou", create=True) as hou,
        ):
            out = Path(tmp) / "draft.bin"
            out.write_bytes(self.kit)
            root = hou.node.return_value
            root.path.return_value = "/obj/fit_basin"
            root.node.return_value = None
            hou.selectedNodes.return_value = [root]
            with self.assertRaisesRegex(ValueError, "/obj/fit_basin/OUT_FITTING.*--only basin"):
                workshop.export_selected(out)
            self.assertEqual(out.read_bytes(), self.kit)

    def test_selection_is_scoped_to_known_objects_and_children(self):
        class Node:
            def __init__(self, path):
                self.path = lambda: path

        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(workshop, "IN_HOUDINI", True),
            patch.object(workshop, "hou", create=True) as hou,
            patch.object(workshop, "compile_kit", return_value=self.kit) as cook,
        ):
            out = Path(tmp) / "draft.bin"
            first, second = list(self.keys)[:2]
            owner = f"/obj/fit_{first}"
            for paths in [[], [owner, "/obj/cam1"], ["/obj/fit_unknown"]]:
                hou.selectedNodes.return_value = [Node(p) for p in paths]
                with self.assertRaises(ValueError):
                    workshop.export_selected(out)
                self.assertFalse(out.exists())
            cook.assert_not_called()
            hou.selectedNodes.return_value = [
                Node(f"/obj/fit_{second}/subnet/edit"),
                Node(owner),
                Node(owner + "/OUT_FITTING"),
            ]
            with patch.object(workshop, "catalogue", wraps=catalogue) as recipes:
                self.assertEqual(workshop.export_selected(out), (first, second))
                self.assertEqual(
                    workshop.export_selected(out, verify=True), (first, second)
                )
                recipes.assert_called_once_with()
            reused = cook.call_args.args[1]
            self.assertEqual(set(reused), set(self.keys) - {first, second})
            cook.return_value = self.kit + b"!"
            with self.assertRaisesRegex(ValueError, "drifted"):
                workshop.export_selected(out, verify=True)
            self.assertEqual(out.read_bytes(), self.kit)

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
