import json
import subprocess
import sys
import tempfile
import unittest
from datetime import date
from pathlib import Path

from check_coverage import evaluate


ROOT = Path(__file__).resolve().parents[1]


def file_coverage(path, covered, count):
    return {
        "filename": path,
        "summary": {
            "lines": {
                "count": count,
                "covered": covered,
                "percent": covered * 100.0 / count,
            }
        },
    }


def report(files):
    count = sum(item["summary"]["lines"]["count"] for item in files)
    covered = sum(item["summary"]["lines"]["covered"] for item in files)
    return {
        "data": [
            {
                "files": files,
                "totals": {
                    "lines": {
                        "count": count,
                        "covered": covered,
                        "percent": covered * 100.0 / count,
                    }
                },
            }
        ]
    }


class CoverageGateTests(unittest.TestCase):
    def test_expired_exemption_fails_the_gate(self):
        current = report([file_coverage("escrow/src/lib.rs", 100, 100)])
        policy = {
            "global_threshold_pct": 95,
            "modules": [
                {"path": "escrow/src/lib.rs", "threshold_pct": 95},
                {
                    "path": "escrow/src/types.rs",
                    "threshold_pct": None,
                    "exemption": {
                        "reason": "temporary fixture",
                        "expires": "2026-12-18",
                    },
                },
            ],
        }

        _, failures = evaluate(current, None, policy, today=date(2026, 12, 19))

        self.assertIn("escrow/src/types.rs: exemption expired on 2026-12-18", failures)

    def test_module_drop_fails_while_global_floor_still_passes(self):
        current = report(
            [
                file_coverage("escrow/src/lib.rs", 94, 100),
                file_coverage("repl-cli/src/repl.rs", 100, 100),
            ]
        )
        baseline = report(
            [
                file_coverage("escrow/src/lib.rs", 96, 100),
                file_coverage("repl-cli/src/repl.rs", 100, 100),
            ]
        )
        policy = {
            "global_threshold_pct": 95,
            "crate_thresholds": [
                {
                    "name": "karis_ky_escrow",
                    "prefix": "escrow/src/",
                    "threshold_pct": 95,
                },
                {
                    "name": "repl-cli",
                    "prefix": "repl-cli/src/",
                    "threshold_pct": 95,
                    "exclude_paths": ["repl-cli/src/main.rs"],
                },
            ],
            "modules": [
                {"path": "escrow/src/lib.rs", "threshold_pct": 95},
                {"path": "repl-cli/src/repl.rs", "threshold_pct": 95},
            ],
        }

        output, failures = evaluate(
            current, baseline, policy, today=date(2026, 12, 19)
        )

        self.assertAlmostEqual(report_coverage(current), 97.0)
        self.assertIn("escrow/src/lib.rs: line coverage 94.00% is below 95.00%", failures)
        self.assertIn("karis_ky_escrow: line coverage 94.00% is below 95.00%", failures)
        self.assertIn("`escrow/src/lib.rs` | 94/100 (94.00%) | -2.00%", output)

    def test_cli_exits_nonzero_and_writes_report_for_module_regression(self):
        current = report(
            [
                file_coverage("escrow/src/lib.rs", 94, 100),
                file_coverage("repl-cli/src/repl.rs", 100, 100),
            ]
        )
        policy = {
            "global_threshold_pct": 95,
            "crate_thresholds": [
                {
                    "name": "karis_ky_escrow",
                    "prefix": "escrow/src/",
                    "threshold_pct": 95,
                },
                {
                    "name": "repl-cli",
                    "prefix": "repl-cli/src/",
                    "threshold_pct": 95,
                    "exclude_paths": ["repl-cli/src/main.rs"],
                },
            ],
            "modules": [
                {"path": "escrow/src/lib.rs", "threshold_pct": 95},
                {"path": "repl-cli/src/repl.rs", "threshold_pct": 95},
            ],
        }

        with tempfile.TemporaryDirectory() as temporary_directory:
            temporary = Path(temporary_directory)
            coverage_path = temporary / "coverage.json"
            policy_path = temporary / "policy.json"
            output_path = temporary / "coverage-summary.md"
            coverage_path.write_text(json.dumps(current), encoding="utf-8")
            policy_path.write_text(json.dumps(policy), encoding="utf-8")

            result = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "scripts/check_coverage.py"),
                    "--coverage",
                    str(coverage_path),
                    "--policy",
                    str(policy_path),
                    "--output",
                    str(output_path),
                ],
                capture_output=True,
                text=True,
                check=False,
            )

            self.assertEqual(result.returncode, 1)
            self.assertIn("escrow/src/lib.rs", result.stdout)
            self.assertIn("FAIL", output_path.read_text(encoding="utf-8"))


def report_coverage(data):
    return data["data"][0]["totals"]["lines"]["percent"]


if __name__ == "__main__":
    unittest.main()
