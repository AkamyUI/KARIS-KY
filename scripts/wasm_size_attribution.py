#!/usr/bin/env python3
"""Generate function-level WASM size attribution with Twiggy."""

import argparse
import json
import subprocess
import sys
from pathlib import Path


def _run_twiggy(args: list[str]) -> str:
    command = ["twiggy", *args]
    result = subprocess.run(command, capture_output=True, text=True, check=False)
    if result.returncode:
        raise RuntimeError(
            f"{' '.join(command)} failed ({result.returncode}):\n{result.stderr}"
        )
    return result.stdout


def _delta_rows(data: list[dict]) -> list[dict]:
    rows = []
    for row in data:
        delta = row.get("delta_bytes")
        if not isinstance(delta, (int, float)):
            continue
        if row.get("name", "").startswith(("Σ [", "... and ")):
            continue
        rows.append({**row, "delta_bytes": int(delta)})
    return rows


def _table(title: str, rows: list[dict], reverse: bool) -> list[str]:
    rows = sorted(
        (row for row in rows if (row["delta_bytes"] > 0) == reverse),
        key=lambda row: (
            -row["delta_bytes"] if reverse else row["delta_bytes"],
            row["name"],
        ),
    )[:10]
    lines = [f"### {title}", "", "| Symbol | Delta |", "|---|---:|"]
    if rows:
        for row in rows:
            symbol = row["name"].replace("|", r"\|").replace("\n", " ")
            lines.append(f"| `{symbol}` | {row['delta_bytes']:+,} B |")
    else:
        lines.append("| _No symbol changes_ | 0 B |")
    lines.append("")
    return lines


def _should_summarize(
    gate_failed: bool, baseline_bytes: int | None, current_bytes: int, threshold: float
) -> bool:
    if gate_failed:
        return True
    if baseline_bytes is None:
        return False
    delta = current_bytes - baseline_bytes
    return bool(baseline_bytes and abs(delta) / baseline_bytes * 100 >= threshold)


def _render_report(
    current_bytes: int,
    baseline_bytes: int | None,
    deltas: list[dict],
    gate_failed: bool,
    threshold: float,
) -> tuple[str, bool]:
    summarize = _should_summarize(
        gate_failed, baseline_bytes, current_bytes, threshold
    )
    lines = ["# WASM Function-Level Size Attribution", ""]
    if baseline_bytes is None:
        lines.append(
            f"Current WASM size: **{current_bytes:,} bytes**. "
            "No comparison WASM was available."
        )
    else:
        delta = current_bytes - baseline_bytes
        delta_percent = delta / baseline_bytes * 100 if baseline_bytes else 0
        lines.append(
            f"Baseline: **{baseline_bytes:,} bytes** · "
            f"Current: **{current_bytes:,} bytes** · "
            f"Delta: **{delta:+,} bytes** "
            f"({delta_percent:+.2f}%)"
        )
    lines.append("")

    if summarize:
        if baseline_bytes is None:
            lines.append(
                "_Symbol deltas are unavailable because no comparison WASM was built._"
            )
            lines.append("")
        else:
            rows = _delta_rows(deltas)
            lines.extend(_table("Top 10 symbol growth", rows, reverse=True))
            lines.extend(_table("Top 10 symbol shrinkage", rows, reverse=False))
    else:
        lines.append(
            f"_Symbol delta tables are omitted from this summary because the total "
            f"WASM size change is below the {threshold:g}% threshold._"
        )
        lines.append("")

    lines.extend(
        [
            "Detailed current-build dominators, top symbols, and raw diff data are "
            "included in the `wasm-size-attribution` artifact.",
            "",
        ]
    )
    return "\n".join(lines), summarize


def generate(
    wasm_path: Path,
    baseline_path: Path | None,
    output_dir: Path,
    summary_path: Path | None,
    gate_failed: bool,
    threshold: float,
) -> None:
    output_dir.mkdir(parents=True, exist_ok=True)
    current_bytes = wasm_path.stat().st_size
    (output_dir / "current-top.json").write_text(
        _run_twiggy(["top", str(wasm_path), "--format", "json", "-n", "50"])
    )
    (output_dir / "current-dominators.txt").write_text(
        _run_twiggy(["dominators", str(wasm_path), "-d", "6", "-r", "100"])
    )

    baseline_bytes = None
    deltas: list[dict] = []
    if baseline_path is not None:
        baseline_bytes = baseline_path.stat().st_size
        diff_output = _run_twiggy(
            ["diff", str(baseline_path), str(wasm_path), "--all", "--format", "json"]
        )
        (output_dir / "symbol-diff.json").write_text(diff_output)
        deltas = _delta_rows(json.loads(diff_output))
    else:
        (output_dir / "symbol-diff.json").write_text("[]\n")

    report, summarize = _render_report(
        current_bytes, baseline_bytes, deltas, gate_failed, threshold
    )
    (output_dir / "report.md").write_text(report)
    if summary_path is not None and summarize:
        with summary_path.open("a") as summary:
            summary.write(report)
    elif summary_path is not None and baseline_bytes is not None:
        delta = current_bytes - baseline_bytes
        with summary_path.open("a") as summary:
            summary.write(
                "## WASM size attribution\n\n"
                f"Total WASM delta: {delta:+,} bytes "
                f"({delta / baseline_bytes * 100:+.2f}%). "
                f"Symbol tables are shown at a {threshold:g}% threshold.\n\n"
            )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wasm", required=True, type=Path, help="Current WASM binary")
    parser.add_argument("--baseline-wasm", type=Path, help="Comparison WASM binary")
    parser.add_argument(
        "--out-dir", required=True, type=Path, help="Attribution report directory"
    )
    parser.add_argument(
        "--summary-path",
        type=Path,
        help="Append a threshold-qualified summary to this file",
    )
    parser.add_argument(
        "--gate-failed",
        action="store_true",
        help="Include symbol tables even when the size delta is below threshold",
    )
    parser.add_argument(
        "--threshold-percent",
        type=float,
        default=1.0,
        help="Absolute total-size delta percentage that triggers summary tables",
    )
    args = parser.parse_args()

    if args.threshold_percent < 0:
        parser.error("--threshold-percent must be non-negative")
    if not args.wasm.is_file():
        parser.error(f"WASM file not found: {args.wasm}")
    if args.baseline_wasm is not None and not args.baseline_wasm.is_file():
        parser.error(f"Baseline WASM file not found: {args.baseline_wasm}")

    try:
        generate(
            args.wasm,
            args.baseline_wasm,
            args.out_dir,
            args.summary_path,
            args.gate_failed,
            args.threshold_percent,
        )
    except (OSError, json.JSONDecodeError, RuntimeError) as error:
        print(f"ERROR: WASM attribution failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
