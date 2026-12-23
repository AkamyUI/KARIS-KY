import unittest

from scripts.wasm_size_attribution import (
    _delta_rows,
    _render_report,
    _should_summarize,
)


class WasmSizeAttributionTests(unittest.TestCase):
    def test_delta_rows_normalizes_twiggy_json_numbers_and_drops_totals(self):
        rows = _delta_rows(
            [
                {"name": "grow", "delta_bytes": 4.0},
                {"name": "shrink", "delta_bytes": -3},
                {"name": "Σ [2 Total Rows]", "delta_bytes": 1.0},
            ]
        )

        self.assertEqual(
            rows,
            [
                {"name": "grow", "delta_bytes": 4},
                {"name": "shrink", "delta_bytes": -3},
            ],
        )

    def test_gate_failure_or_threshold_breach_triggers_summary_tables(self):
        self.assertTrue(_should_summarize(True, 10_000, 10_001, 1.0))
        self.assertTrue(_should_summarize(False, 10_000, 10_100, 1.0))
        self.assertFalse(_should_summarize(False, 10_000, 10_099, 1.0))

    def test_report_splits_largest_growth_and_shrinkage_symbols(self):
        deltas = [
            {"name": "added|function", "delta_bytes": 30},
            {"name": "removed_function", "delta_bytes": -20},
        ]

        report, summarize = _render_report(10_200, 10_000, deltas, False, 1.0)

        self.assertTrue(summarize)
        self.assertIn("`added\\|function` | +30 B", report)
        self.assertIn("`removed_function` | -20 B", report)
        self.assertLess(
            report.index("Top 10 symbol growth"),
            report.index("Top 10 symbol shrinkage"),
        )

    def test_report_limits_each_direction_to_ten_symbols(self):
        deltas = [
            {"name": f"growth_{size}", "delta_bytes": size}
            for size in range(1, 13)
        ] + [
            {"name": f"shrink_{size}", "delta_bytes": -size}
            for size in range(1, 13)
        ]

        report, _ = _render_report(11_000, 10_000, deltas, True, 1.0)

        self.assertIn("`growth_12` | +12 B", report)
        self.assertNotIn("`growth_2` | +2 B", report)
        self.assertIn("`shrink_12` | -12 B", report)
        self.assertNotIn("`shrink_2` | -2 B", report)


if __name__ == "__main__":
    unittest.main()
