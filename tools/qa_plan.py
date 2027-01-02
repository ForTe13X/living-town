"""Build the smallest Cargo invocations that cover the requested checks.

Libtest accepts a union of substring filters. A test matching two filters
runs once, and still supplies evidence for both. The workspace mode runs
all debug targets once. Only the timing benchmarks require a release build.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path


@dataclass
class StepSpec:
    step_id: str
    tier: int
    name: str
    cmd: list[str]
    timeout_s: float = 600.0
    filters: tuple[str, ...] = ()
    metric_tag: str = ""

    def child_env(self, env: dict[str, str], *, windows: bool) -> dict[str, str]:
        if self.step_id == "workspace" and self.metric_tag:
            # The client emits its own measurements. Keep ordinary libtest
            # output captured, including debug timings from the simulation.
            env = {**env, "SL_QA_WORKSPACE_METRICS": "1"}
        # Each Windows workspace linker maps another multi-GiB game
        # library. Bound concurrent links without serializing the tests
        # or the simulation workers, including for --workers > 3.
        if windows and self.step_id == "workspace":
            jobs = env.get("CARGO_BUILD_JOBS", "")
            if not jobs or (jobs.isdecimal() and int(jobs) > 3):
                return {**env, "CARGO_BUILD_JOBS": "3"}
        # MSVC can still write a large PDB from debug dependencies. Limit
        # this override to the focused client invocation and respect callers
        # that already configure their linker.
        if (windows and self.step_id.startswith("focus.bevy_client.")
                and not any(k in env for k in ("LINK", "_LINK_"))
                and env.get("CARGO_BUILD_TARGET", "msvc").endswith("msvc")):
            return {**env, "_LINK_": "/DEBUG:NONE"}
        return env


# Keep the selection small and explicit. A successful Cargo exit with
# zero selected tests is a missing check.
_SANDBOX = (
    "acoustics_simd",
    "policy_simd",
    "survival_lisp",
    "tensor_network",
    "ttn_simd",
    "tiers",
)
_CLIENT = ("smooth_gi_tt", "native_movie::simd")
_ROADS = ("urban_v3_ribbons", "passage_audit")
_ROOFLINE = "qa_tier2_polyglot_roofline"
_CLIENT_METRICS = "qa_tier1_consolidated_gates"
# These are the two large libraries shared by the terrain, simulation and
# client checks. Reuse one test artifact per library across all selections.
# Optimize the generator used by every region test. Keep debug assertions
# and overflow checks, and leave the dev and release profiles alone.
_SIM_TEST = (
    "--config", "profile.test.package.worldgen.debug=0",
    "--config", "profile.test.package.worldgen.opt-level=2",
    "--config", "profile.test.package.sandbox_world.debug=0",
)
_CLIENT_TEST = ("--config", "profile.test.package.bevy_client.debug=0")


def _tests(
    tier: int,
    package: str,
    *,
    filters: tuple[str, ...] = (),
    targets: tuple[str, ...] = (),
    release: bool = False,
    prefix: str | None = None,
    include_ignored: bool = False,
) -> StepSpec:
    """Use a separate process for each package, profile and target type."""
    command = ["cargo", "test", "--locked", "-p", package]
    # Standalone worldgen defaults omit some game worlds and their tests.
    # Match both consumers, including when verifying a single module.
    if package == "worldgen":
        command.extend(("--features", "legacy-worldgen"))
    # Share the smaller client archive across debug checks. Only the
    # focused path opts out of the normal level of optimization.
    if not release and package == "bevy_client":
        command.extend(_CLIENT_TEST)
        if prefix == "focus":
            command.extend(("--config", "profile.test.package.bevy_client.opt-level=0"))
    if not release and package in ("worldgen", "sandbox_world", "bevy_client"):
        command.extend(_SIM_TEST)
    label = package
    if targets:
        label += ".integration"
        if filters:
            label += "." + targets[0]
        command.append("--no-fail-fast")
        for target in targets:
            command.extend(("--test", target))
    elif filters:
        label += ".lib"
        command.append("--lib")
    if release:
        command.append("--release")
    command.extend(("--", "--format=pretty"))
    if include_ignored:
        command.append("--include-ignored")
    command.extend(filters)
    if release or _CLIENT_METRICS in targets:
        command.append("--show-output")
    if release:
        # A timing gate should not race the next benchmark for a CPU.
        command.append("--test-threads=1")
    name = package + ("/" + targets[0] if targets and filters else "")
    name += " " + (", ".join(filters or targets) or "tests")
    return StepSpec(
        f"{prefix or 't' + str(tier)}.{label}",
        tier,
        name,
        command,
        timeout_s=3600,
        filters=filters,
        metric_tag="" if filters else (
            "QA_T2_METRIC" if _ROOFLINE in targets
            else "QA_T1_METRIC" if _CLIENT_METRICS in targets
            else ""
        ),
    )


def focus_steps(patterns: list[str], *, include_ignored: bool = False) -> list[StepSpec]:
    """Use one libtest invocation per library or named integration binary."""
    if not patterns:
        raise ValueError("Provide at least one crate::filter or crate/target::filter")
    grouped: dict[tuple[str, str], list[str]] = {}
    for item in patterns:
        selector, _, pattern = item.partition("::")
        if (
            not re.fullmatch(r"\w[\w-]*(?:/\w[\w-]*)?", selector, re.ASCII)
            or not pattern.strip()
            or pattern.startswith("-")
            or pattern.strip() != pattern
        ):
            raise ValueError(f"Expected crate::filter or crate/target::filter, got {item!r}")
        package, _, target = selector.partition("/")
        grouped.setdefault((package, target), []).append(pattern)
    return [
        _tests(
            0, pkg, filters=tuple(dict.fromkeys(filters)), targets=(target,) if target else (),
            prefix="focus", include_ignored=include_ignored,
        )
        for (pkg, target), filters in grouped.items()
    ]


def build_verify_steps(
    *, tier: int, python_exe: str, fab_out: Path, workspace: bool = False
) -> list[StepSpec]:
    lint_scope = "--all-targets" if workspace else "--lib"
    steps = [
        StepSpec(
            "t0.fmt", 0, "Workspace formatting", ["cargo", "fmt", "--all", "--check"]
        ),
        StepSpec(
            "t0.clippy",
            0,
            f"Workspace Clippy {lint_scope}",
            [
                "cargo",
                "clippy",
                "--workspace",
                lint_scope,
                "--locked",
                "--",
                "-D",
                "warnings",
            ],
            timeout_s=3600,
        ),
    ]
    if workspace:
        steps.append(
            StepSpec(
                "workspace",
                0,
                "All workspace targets",
                [
                    "cargo",
                    "test",
                    "--workspace",
                    "--locked",
                    "--no-fail-fast",
                    *_SIM_TEST,
                    *_CLIENT_TEST,
                    "--",
                    "--format=pretty",
                ],
                timeout_s=8 * 3600,
                metric_tag="QA_T1_METRIC" if tier >= 1 else "",
            )
        )
        # Discovery descends into Python packages only. Houdini and the
        # art pipeline are script directories with their own import roots.
        for key, directory in (
            ("pipeline", "tools"),
            ("art", "tools/art_pipeline"),
            ("fittings", "tools/houdini"),
        ):
            steps.append(
                StepSpec(
                    f"workspace.{key}",
                    0,
                    f"Python {key} tests",
                    [
                        python_exe,
                        "-B",
                        "-m",
                        "unittest",
                        "discover",
                        "-s",
                        directory,
                        "-p",
                        "test_*.py",
                    ],
                )
            )
    else:
        sandbox = _SANDBOX + (
            ("animation_critic", "axiomatic_ontology") if tier >= 1 else ()
        )
        steps.extend(
            (
                _tests(0, "art_baker"),
                _tests(min(tier, 1), "sandbox_world", filters=sandbox),
                _tests(0, "bevy_client", filters=_CLIENT),
            )
        )
        if tier >= 1:
            client = ("advanced_critic_gates_g1_g8", "headless_plugins", _CLIENT_METRICS)
            steps.extend(
                (
                    _tests(1, "worldgen", filters=_ROADS),
                    _tests(1, "bevy_client", targets=client),
                    _tests(
                        1,
                        "sandbox_world",
                        targets=(
                            "save_unification_v54",
                            "driving_transit_plaza_snapshot_v54",
                        ),
                    ),
                )
            )
    steps.extend(
        (
            StepSpec(
                "t0.fab_audit",
                0,
                "Asset library validation and Fab audit",
                [
                    python_exe,
                    "tools/validate_asset_library.py",
                    "--fab-audit",
                    str(fab_out),
                ],
            ),
            StepSpec(
                "t0.visual_diff_selftest",
                0,
                "Visual comparison self-test",
                [python_exe, "tools/ci_dual_gpu_visual_diff.py", "--self-test"],
            ),
        )
    )
    if tier >= 2:
        # The client checks packed sizes, numerical agreement and movie
        # state. Its tier 1 run above already supplies every measurement.
        steps.append(_tests(2, "sandbox_world", targets=(_ROOFLINE,), release=True))
    return steps


def build_bench_steps() -> list[StepSpec]:
    return [
        _tests(2, "sandbox_world", targets=(_ROOFLINE,), release=True, prefix="bench"),
        _tests(
            2,
            "sandbox_world",
            filters=("acoustics_simd", "ttn_simd", "tiers"),
            release=True,
            prefix="bench",
        ),
        _tests(
            2,
            "bevy_client",
            filters=("native_movie::simd", "smooth_gi_tt_simd"),
            release=True,
            prefix="bench",
        ),
    ]


_SUMMARY = re.compile(
    r"^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;",
    re.MULTILINE,
)
_CASE = re.compile(r"^test (.+?) \.\.\. ok(?: \([^)]+\))?$", re.MULTILINE)


_SUITE = re.compile(r"^\s*Running (.+?) \((.+)\)$")
_DURATION = re.compile(r"finished in ([\d.]+)s$")
_SLOW = re.compile(r"^test (.+) has been running for over \d+ seconds$")


def workspace_timings(output: str) -> list[dict]:
    """Read Cargo's merged transcript, including failing targets and doctests."""
    suites = []
    target, binary, slow = "", "", []
    for line in output.splitlines():
        if start := _SUITE.match(line):
            target, path = start.groups()
            binary = path.replace("\\", "/").split("/")[-1].removesuffix(".exe")
            if target.startswith("unittests "):
                target = re.sub(r"-[a-f0-9]{16}$", "", binary) + " " + target[10:]
        elif line.lstrip().startswith("Doc-tests "):
            target = line.strip()
        elif long := _SLOW.match(line):
            slow.append(long[1])
        elif summary := _SUMMARY.match(line):
            elapsed = _DURATION.search(line)
            suites.append(
                {
                    "target": target,
                    "binary": binary,
                    "passed": int(summary[1]),
                    "failed": int(summary[2]),
                    "ignored": int(summary[3]),
                    "seconds": float(elapsed[1]) if elapsed else None,
                    "over_60s": list(dict.fromkeys(slow)),
                }
            )
            target, binary, slow = "", "", []
    return sorted(suites, key=lambda s: s["seconds"] or 0, reverse=True)


def measure_tests(spec: StepSpec, output: str) -> tuple[dict, str]:
    """Count executed tests separately from filter membership."""
    if spec.cmd[1:5] == ["-B", "-m", "unittest", "discover"]:
        counts = re.findall(r"^Ran (\d+) tests? in ", output, re.MULTILINE)
        if not counts or not int(counts[-1]):
            return {}, "No Python tests executed"
        skipped = re.search(r"^OK .*skipped=(\d+)", output, re.MULTILINE)
        ignored = int(skipped[1]) if skipped else 0
        ran = int(counts[-1]) - ignored
        if not re.search(r"^OK(?:$| \()", output, re.MULTILINE) or ran < 1:
            return {}, "No successful Python test run"
        return {
            "passed": ran, "ignored": ignored, "failed": 0,
            "targets": 1, "matches": {},
        }, ""
    if spec.cmd[:2] != ["cargo", "test"]:
        return {}, ""
    summaries = _SUMMARY.findall(output)
    passed = sum(int(row[0]) for row in summaries)
    failed = sum(int(row[1]) for row in summaries)
    ignored = sum(int(row[2]) for row in summaries)
    names = _CASE.findall(output) if spec.filters else []
    counts = {f: sum(f in name for name in names) for f in spec.filters}
    evidence = {
        "passed": passed,
        "failed": failed,
        "ignored": ignored,
        "targets": len(summaries),
        "matches": counts,
    }
    if spec.step_id == "workspace":
        evidence["suites"] = workspace_timings(output)
    if failed:
        return evidence, f"{failed} tests failed"
    missing = [k for k, v in counts.items() if not v]
    if missing:
        return evidence, "No passing tests for " + ", ".join(missing)
    if not passed:
        return evidence, "No tests passed"
    if spec.filters and len(names) != passed:
        return evidence, "Incomplete per-test report"
    targets = spec.cmd.count("--test")
    if targets and (
        len(summaries) != targets or any(int(r[0]) == 0 for r in summaries)
    ):
        return evidence, "A requested integration suite ran no passing tests"
    return evidence, ""
