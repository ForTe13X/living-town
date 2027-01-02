"""Selection is a union within one executable. Missing coverage is a failure."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import sl_pipeline
from pipeline_process import run_command
from qa_plan import build_bench_steps, build_verify_steps, focus_steps, measure_tests


def plan(tier, workspace=False):
    return build_verify_steps(
        tier=tier,
        python_exe=sys.executable,
        fab_out=Path("score.json"),
        workspace=workspace,
    )


def summary(n):
    return f"test result: ok. {n} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s\n"


class SelectionTest(unittest.TestCase):
    def test_group_filters_and_count_each_test_once(self):
        steps = focus_steps(["a::counter", "b::tools::", "a::water", "a::counter"])
        self.assertEqual(
            [s.filters for s in steps], [("counter", "water"), ("tools::",)]
        )
        self.assertEqual(steps[0].cmd.count("counter"), 1)
        out = "test counter::water ... ok\ntest counter::stop ... ok\n" + summary(2)
        report, error = measure_tests(steps[0], out)
        self.assertFalse(error)
        self.assertEqual(report["passed"], 2)
        self.assertEqual(report["matches"], {"counter": 2, "water": 1})

    def test_integration_filters_are_local_to_one_executable(self):
        lib, plans, sites = focus_steps([
            "worldgen::doors", "worldgen/buildings::doors", "worldgen/buildings::kitchen",
            "worldgen/regional::kitchen", "worldgen/buildings::doors",
        ])
        self.assertIn("--lib", lib.cmd)
        self.assertEqual(len({s.step_id for s in (lib, plans, sites)}), 3)
        for spec, target in ((plans, "buildings"), (sites, "regional")):
            self.assertNotIn("--lib", spec.cmd)
            self.assertEqual(spec.cmd[spec.cmd.index("--test") + 1], target)
            self.assertIn("legacy-worldgen", spec.cmd)
        self.assertEqual(plans.filters, ("doors", "kitchen"))
        self.assertEqual(sites.filters, ("kitchen",))
        output = "test kitchen::service ... ok\n" + summary(1)
        self.assertFalse(measure_tests(sites, output)[1])
        self.assertIn("doors", measure_tests(plans, output)[1])

    def test_debug_checks_reuse_the_simulation_and_only_focus_skips_client_optimization(self):
        client, world = focus_steps(
            ["bevy_client::meadow_gpu", "worldgen::streets"], include_ignored=True
        )
        args, tests = client.cmd[:client.cmd.index("--")], client.cmd[client.cmd.index("--") + 1:]
        self.assertIn("profile.test.package.bevy_client.opt-level=0", args)
        self.assertIn("profile.test.package.bevy_client.debug=0", args)
        self.assertEqual(tests, ["--format=pretty", "--include-ignored", "meadow_gpu"])
        self.assertNotIn("--features", client.cmd)
        roads = next(s for s in plan(1) if s.step_id == "t1.worldgen.lib")
        for step in (world, roads, focus_steps(["worldgen::lake_grade"])[0]):
            cargo = step.cmd[:step.cmd.index("--")]
            self.assertEqual(cargo[cargo.index("--features") + 1], "legacy-worldgen")
        env = {"CARGO_BUILD_JOBS": "4"}
        self.assertEqual(client.child_env(env, windows=True), {**env, "_LINK_": "/DEBUG:NONE"})
        self.assertNotIn("_LINK_", env)
        self.assertIs(client.child_env(env, windows=False), env)
        self.assertIs(world.child_env(env, windows=True), env)
        for custom in ({"LINK": "/MAP"}, {"_LINK_": "/DEBUG"}, {"CARGO_BUILD_TARGET": "x86_64-pc-windows-gnu"}):
            self.assertIs(client.child_env(custom, windows=True), custom)
        for spec in plan(2) + plan(2, True) + build_bench_steps():
            self.assertNotIn("profile.test.package.bevy_client.opt-level=0", spec.cmd)
            self.assertNotIn("--include-ignored", spec.cmd)
            if spec.step_id != "workspace":
                self.assertIs(spec.child_env(env, windows=True), env)
        for step in [world, client, *plan(2), *plan(2, True), *build_bench_steps()]:
            cmd = step.cmd
            shared = (cmd[:2] == ["cargo", "test"] and "--release" not in cmd
                      and any(p in cmd for p in ("--workspace", "worldgen", "sandbox_world", "bevy_client")))
            for package in ("worldgen", "sandbox_world"):
                arg = f"profile.test.package.{package}.debug=0"
                self.assertEqual(cmd.count(arg), int(shared), step.step_id)
            self.assertEqual(cmd.count("profile.test.package.bevy_client.debug=0"),
                             int(shared and ("bevy_client" in cmd or "--workspace" in cmd)), step.step_id)
            self.assertEqual(cmd.count("profile.test.package.worldgen.opt-level=2"),
                             int(shared), step.step_id)
        self.assertNotIn("--include-ignored", focus_steps(["bevy_client::swath"])[0].cmd)

    def test_windows_workspace_limits_links_independently_of_simulation_workers(self):
        workspace = next(s for s in plan(0, True) if s.step_id == "workspace")
        for count in (1, 2, 3, 4, 10, 16):
            env = {"CARGO_BUILD_JOBS": str(count), "RAYON_NUM_THREADS": "12", "RUST_TEST_THREADS": "8"}
            child = workspace.child_env(env, windows=True)
            self.assertEqual(child, {**env, "CARGO_BUILD_JOBS": str(min(count, 3))})
            self.assertEqual(env["CARGO_BUILD_JOBS"], str(count))
            self.assertIs(workspace.child_env(env, windows=False), env)
        self.assertEqual(workspace.child_env({}, windows=True), {"CARGO_BUILD_JOBS": "3"})

    def test_empty_ignored_or_renamed_tests_cannot_turn_green(self):
        step = focus_steps(["a::lights", "a::seat"])[0]
        for out in [
            "",
            summary(0),
            "test lights ... ok\ntest seat ... ignored\n" + summary(1),
        ]:
            result = subprocess.CompletedProcess(step.cmd, 0, out, "")
            with patch.object(sl_pipeline, "run_command", return_value=result):
                r = sl_pipeline.run_step(step, repo=Path.cwd(), env={}, dry_run=False)
            self.assertEqual(r.status, "fail")
            self.assertNotEqual(r.exit_code, 0)
            self.assertIn("seat", r.note)
        for arg in ["", "app", "x::", "x::--ignored", "--all::x", "::x",
                    "x/::y", "x/a/b::y", "x/--all::y", "x/../a::y"]:
            with self.assertRaises(ValueError):
                focus_steps([arg])

    def test_profiles_cover_their_targets_without_repeated_debug_work(self):
        for steps in [plan(0), plan(1), plan(2), plan(2, True), build_bench_steps()]:
            self.assertEqual(len(steps), len({s.step_id for s in steps}))
            groups = set()
            for s in steps:
                if s.cmd[:2] != ["cargo", "test"]:
                    continue
                self.assertIn("--locked", s.cmd)
                if "--lib" in s.cmd:
                    group = (s.cmd[s.cmd.index("-p") + 1], "--release" in s.cmd)
                    self.assertNotIn(group, groups)
                    groups.add(group)
        short = [s for s in plan(2) if s.cmd[:2] == ["cargo", "test"]]
        full = [s for s in plan(2, True) if s.cmd[:2] == ["cargo", "test"]]
        self.assertEqual(
            [s.cmd for s in full if "--release" in s.cmd],
            [s.cmd for s in short if "--release" in s.cmd],
        )
        self.assertEqual(
            [s.step_id for s in full if "--release" not in s.cmd], ["workspace"]
        )
        self.assertTrue(any("--all-targets" in s.cmd for s in plan(1, True)))
        for steps in (plan(1), plan(2)):
            integration = [
                arg
                for s in steps
                for i, arg in enumerate(s.cmd)
                if i and s.cmd[i - 1] == "--test"
            ]
            self.assertEqual(len(integration), len(set(integration)))
            self.assertIn("qa_tier1_consolidated_gates", integration)
            self.assertIn("driving_transit_plaza_snapshot_v54", integration)
        pair = next(s for s in short if s.cmd.count("--test") == 2)
        self.assertTrue(measure_tests(pair, summary(2))[1])
        self.assertTrue(measure_tests(pair, summary(2) + summary(0))[1])
        self.assertFalse(measure_tests(pair, summary(2) + summary(1))[1])

    def test_common_options_on_either_side_of_the_command(self):
        parser = sl_pipeline.build_arg_parser()
        for args in (
            ["--dry-run", "--repo", "demo", "cleanup"],
            ["cleanup", "--plan-only", "--repo", "demo"],
        ):
            options = parser.parse_args(args)
            self.assertTrue(options.dry_run)
            self.assertEqual(options.repo, Path("demo"))

    def test_bake_checks_fortran_coverage_without_running_the_library_twice(self):
        steps = sl_pipeline.build_bake_steps(
            python_exe=sys.executable, fab_out=Path("f"), fortran=True
        )
        (tests,) = [s for s in steps if s.cmd[:2] == ["cargo", "test"]]
        self.assertIn("--show-output", tests.cmd)
        self.assertTrue(measure_tests(tests, "test maps ... ok\n" + summary(1))[1])
        self.assertFalse(
            measure_tests(tests, "test fortran_gi::compile ... ok\n" + summary(1))[1]
        )

    def test_workspace_report_preserves_slow_and_failed_tests(self):
        sample = (
            "     Running unittests src\\lib.rs (E:\\target\\debug\\deps\\worldgen-0123456789abcdef.exe)\n"
            "test regions::walk has been running for over 60 seconds\n"
            "test regions::walk ... FAILED\n"
            "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 64.5s\n"
            "     Running tests/building.rs (/tmp/debug/deps/building-0123456789abcdef)\n"
            + summary(4)
            + "   Doc-tests worldgen\n"
            + summary(0)
        )
        spec = next(s for s in plan(0, True) if s.step_id == "workspace")
        evidence, error = measure_tests(spec, sample)
        self.assertTrue(error)
        self.assertEqual(evidence["passed"], 5)
        self.assertEqual(evidence["failed"], 1)
        long, quick, docs = evidence["suites"]
        self.assertEqual(
            (long["target"], long["seconds"]), ("worldgen src\\lib.rs", 64.5)
        )
        self.assertEqual(long["over_60s"], ["regions::walk"])
        self.assertEqual(quick["target"], "tests/building.rs")
        self.assertEqual(docs["target"], "Doc-tests worldgen")
        self.assertEqual(docs["over_60s"], [])

    def test_metrics_keep_seed_and_fail_on_wrong_units_missing_or_negative_evidence(self):
        lines = [
            f"QA_T1_METRIC name=slgi01_seed{seed}_{suffix} value={value} unit={unit} pass=true"
            for seed in (42, 99173)
            for suffix, value, unit in (
                ("packed_bytes", 2048, "bytes"),
                ("compression_ratio", 32, "x"),
                ("amortized_fmas", 6, "fmas"),
            )
        ]
        metrics = sl_pipeline.parse_qa_metrics("\n".join(lines))
        self.assertEqual(sl_pipeline.evaluate_regression_floors(metrics)["checked"], 6)
        self.assertFalse(sl_pipeline.missing_metrics("QA_T1_METRIC", metrics))
        self.assertIn("seed99173_amortized_fmas", sl_pipeline.missing_metrics("QA_T1_METRIC", metrics[:-1]))
        self.assertIn("slisp01_policy_102k_us", sl_pipeline.missing_metrics("QA_T2_METRIC", []))
        for line in (lines[0].replace("true", "false"), lines[0].replace("unit=bytes", "unit=KB")):
            result = sl_pipeline.evaluate_regression_floors(sl_pipeline.parse_qa_metrics(line))
            self.assertEqual(result["failed_count"], 1)
        for workspace in (False, True):
            tagged = [s for s in plan(2, workspace) if s.metric_tag]
            self.assertEqual([s.metric_tag for s in tagged], ["QA_T1_METRIC", "QA_T2_METRIC"])
            client, timing = tagged
            self.assertNotIn("--release", client.cmd)
            self.assertIn("--release", timing.cmd)
            self.assertIn("qa_tier2_polyglot_roofline", timing.cmd)
            if workspace:
                self.assertEqual(client.step_id, "workspace")
                self.assertNotIn("--show-output", client.cmd)
                for windows in (True, False):
                    env = client.child_env({}, windows=windows)
                    self.assertEqual(env["SL_QA_WORKSPACE_METRICS"], "1")
            else:
                self.assertIn("--show-output", client.cmd)

    def test_python_discovery_requires_executed_tests(self):
        steps = [s for s in plan(2, True) if "-m" in s.cmd and "unittest" in s.cmd]
        spec = next(s for s in steps if s.step_id == "workspace.pipeline")
        # A package is discovered from its parent, while script directories
        # need a separate invocation. Reject gaps and duplicate runs.
        root = Path(__file__).resolve().parent
        folders = set()
        for folder in {p.parent for p in root.rglob("test_*.py")}:
            while folder != root and (folder / "__init__.py").is_file():
                folder = folder.parent
            folders.add(folder.relative_to(root.parent).as_posix())
        self.assertCountEqual([s.cmd[-3] for s in steps], folders)
        self.assertEqual(spec.cmd[-4:], ["-s", "tools", "-p", "test_*.py"])
        for count, ignored in [(0, 0), (1, 1), (12, 1)]:
            report, error = measure_tests(spec, f"Ran {count} tests in 0.2s\n\nOK (skipped={ignored})\n")
            self.assertEqual(bool(error), count == ignored)
            if not error:
                self.assertEqual(report, {
                    "passed": count - ignored, "ignored": ignored, "failed": 0,
                    "targets": 1, "matches": {},
                })

    def test_workspace_log_contains_both_streams(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "workspace.log"
            result = run_command(
                [
                    sys.executable,
                    "-c",
                    "import sys;print('tests');print('cargo',file=sys.stderr)",
                ],
                timeout=10,
                transcript=path,
            )
            self.assertEqual(result.returncode, 0)
            self.assertEqual(result.stdout, path.read_text(encoding="utf-8"))
            self.assertEqual(set(result.stdout.splitlines()), {"cargo", "tests"})


if __name__ == "__main__":
    unittest.main()
