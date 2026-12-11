"""Regression test: every Python runner under tools/ must use proc_guard instead of raw subprocess/pools."""

from __future__ import annotations

import ast
from pathlib import Path
import unittest


TOOLS_ROOT = Path(__file__).resolve().parents[1]
ALLOWLIST = {
    "common/proc_guard.py",
    "common/test_proc_guard.py",
    "common/test_tools_subprocess_audit.py",
}
FORBIDDEN_SUBPROCESS = {
    "subprocess.Popen",
    "subprocess.run",
    "subprocess.call",
    "subprocess.check_call",
    "subprocess.check_output",
    "os.system",
    "os.popen",
}
POOL_CALLS = {
    "ThreadPoolExecutor",
    "ProcessPoolExecutor",
    "concurrent.futures.ThreadPoolExecutor",
    "concurrent.futures.ProcessPoolExecutor",
    "multiprocessing.Pool",
}


class ToolsSubprocessAuditTest(unittest.TestCase):
    def test_no_unguarded_subprocess_or_unbounded_pools_in_tools(self) -> None:
        violations: list[str] = []
        for path in sorted(TOOLS_ROOT.rglob("*.py")):
            rel = path.relative_to(TOOLS_ROOT).as_posix()
            if rel in ALLOWLIST:
                continue
            tree = ast.parse(path.read_text(encoding="utf-8", errors="replace"), filename=str(path))
            for node in ast.walk(tree):
                if not isinstance(node, ast.Call):
                    continue
                target = ast.unparse(node.func)
                if target in FORBIDDEN_SUBPROCESS:
                    violations.append(f"{rel}:{node.lineno}: unguarded {target}()")
                elif target in POOL_CALLS:
                    mw = next((kw.value for kw in node.keywords if kw.arg == "max_workers"), None)
                    if mw is None or "bounded_workers" not in ast.unparse(mw):
                        violations.append(
                            f"{rel}:{node.lineno}: {target}() must use max_workers=bounded_workers(...)"
                        )
        self.assertEqual(
            violations,
            [],
            "Unguarded subprocess/pool calls found:\n" + "\n".join(violations),
        )


if __name__ == "__main__":
    unittest.main()
