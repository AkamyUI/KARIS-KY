#!/usr/bin/env python3
"""Render staged simulation benchmark CSV metrics into a GitHub Actions summary."""

import argparse
import csv
import os
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("csv_path", type=Path)
    parser.add_argument("--summary", type=Path, default=os.environ.get("GITHUB_STEP_SUMMARY"))
    args = parser.parse_args()

    if args.summary is None:
        parser.error("--summary or GITHUB_STEP_SUMMARY is required")

    lines = ["## Simulation lifecycle benchmark", ""]
    if not args.csv_path.is_file():
        lines.extend(["Benchmark CSV was not produced.", ""])
    else:
        with args.csv_path.open(newline="", encoding="utf-8") as csv_file:
            rows = list(csv.DictReader(csv_file))
        required = {
            "seed",
            "investor_count",
            "scenario_mix",
            "funding_elapsed_us",
            "funding_cpu_instructions",
            "funding_ledger_entries_after",
            "funding_ledger_entries_delta",
            "settle_elapsed_us",
            "settle_cpu_instructions",
            "settle_ledger_entries_after",
            "settle_ledger_entries_delta",
            "claims_elapsed_us",
            "claims_cpu_instructions",
            "claims_ledger_entries_after",
            "claims_ledger_entries_delta",
        }
        if not rows or not required.issubset(rows[0]):
            raise ValueError(f"{args.csv_path} is empty or missing required benchmark columns")

        lines.extend(
            [
                "| Investors | Funding ms / CPU | Settle ms / CPU | Claims ms / CPU | "
                "Ledger entries after funding / settle / claims | Seed / scenario |",
                "|---:|---:|---:|---:|---:|---|",
            ]
        )
        for row in rows:
            funding_ms = int(row["funding_elapsed_us"]) / 1000
            settle_ms = int(row["settle_elapsed_us"]) / 1000
            claims_ms = int(row["claims_elapsed_us"]) / 1000
            ledger = " / ".join(
                f'{row[f"{phase}_ledger_entries_after"]} '
                f'({int(row[f"{phase}_ledger_entries_delta"]):+})'
                for phase in ("funding", "settle", "claims")
            )
            lines.append(
                f'| {row["investor_count"]} '
                f'| {funding_ms:.3f} ms / {int(row["funding_cpu_instructions"]):,} '
                f'| {settle_ms:.3f} ms / {int(row["settle_cpu_instructions"]):,} '
                f'| {claims_ms:.3f} ms / {int(row["claims_cpu_instructions"]):,} '
                f'| {ledger} | {row["seed"]} / `{row["scenario_mix"]}` |'
            )
        lines.extend(["", f"CSV: `{args.csv_path}`", ""])

    args.summary.parent.mkdir(parents=True, exist_ok=True)
    with args.summary.open("a", encoding="utf-8") as summary_file:
        summary_file.write("\n".join(lines))


if __name__ == "__main__":
    main()
