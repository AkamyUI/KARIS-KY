#!/usr/bin/env python3
"""Enforce the repository's global and per-module line coverage policy."""

import argparse
import json
import sys
from datetime import date
from pathlib import Path


def normalize_path(filename):
    normalized = filename.replace("\\", "/")
    for marker in ("escrow/src/", "repl-cli/src/"):
        index = normalized.rfind(marker)
        if index >= 0:
            return normalized[index:]
    return normalized.removeprefix("./")


def line_metrics(item):
    lines = item.get("summary", {}).get("lines", {})
    count = int(lines.get("count", 0))
    covered = int(lines.get("covered", 0))
    percent = float(lines.get("percent", 0.0))
    return count, covered, percent


def coverage_files(data):
    return {
        normalize_path(item["filename"]): item
        for item in data.get("data", [{}])[0].get("files", [])
        if item.get("filename")
    }


def total_metrics(data):
    lines = data.get("data", [{}])[0].get("totals", {}).get("lines", {})
    count = int(lines.get("count", 0))
    covered = int(lines.get("covered", 0))
    percent = float(lines.get("percent", 0.0))
    return count, covered, percent


def prefix_metrics(files, prefix, excluded_paths=()):
    excluded_paths = set(excluded_paths)
    matching = [
        line_metrics(item)
        for path, item in files.items()
        if path.startswith(prefix) and path not in excluded_paths
    ]
    count = sum(item[0] for item in matching)
    covered = sum(item[1] for item in matching)
    percent = covered * 100.0 / count if count else 0.0
    return count, covered, percent


def validate_exemptions(policy, today):
    failures = []
    for item in policy.get("modules", []) + policy.get("non_rust_scopes", []):
        if item.get("threshold_pct") is not None:
            continue
        exemption = item.get("exemption", {})
        reason = exemption.get("reason", "").strip()
        expires = exemption.get("expires", "")
        try:
            expiry_date = date.fromisoformat(expires)
        except ValueError:
            failures.append(f"{item.get('path')}: exemption requires an ISO expiry date")
            continue
        if not reason:
            failures.append(f"{item.get('path')}: exemption requires a reason")
        if expiry_date < today:
            failures.append(f"{item.get('path')}: exemption expired on {expires}")
    for item in policy.get("rust_prefix_exemptions", []):
        reason = item.get("reason", "").strip()
        expires = item.get("expires", "")
        try:
            expiry_date = date.fromisoformat(expires)
        except ValueError:
            failures.append(f"{item.get('prefix')}: exemption requires an ISO expiry date")
            continue
        if not reason:
            failures.append(f"{item.get('prefix')}: exemption requires a reason")
        if expiry_date < today:
            failures.append(f"{item.get('prefix')}: exemption expired on {expires}")
    return failures


def evaluate(current, baseline, policy, today=None):
    today = today or date.today()
    failures = validate_exemptions(policy, today)
    current_files = coverage_files(current)
    baseline_files = coverage_files(baseline) if baseline else {}
    global_count, global_covered, global_pct = total_metrics(current)
    global_floor = float(policy["global_threshold_pct"])
    if global_count <= 0:
        failures.append("Workspace coverage report contains no executable lines")
    elif global_pct < global_floor:
        failures.append(
            f"Workspace line coverage {global_pct:.2f}% is below {global_floor:.2f}%"
        )

    crate_rows = []
    for crate in policy.get("crate_thresholds", []):
        prefix = crate["prefix"]
        floor = float(crate["threshold_pct"])
        excluded_paths = crate.get("exclude_paths", [])
        count, covered, percent = prefix_metrics(
            current_files, prefix, excluded_paths
        )
        baseline_count, baseline_covered, baseline_pct = prefix_metrics(
            baseline_files, prefix, excluded_paths
        )
        delta = (
            "n/a"
            if baseline is None or baseline_count == 0
            else f"{percent - baseline_pct:+.2f}%"
        )
        status = "PASS" if count > 0 and percent >= floor else "FAIL"
        crate_rows.append(
            f"| `{crate['name']}` | {covered}/{count} ({percent:.2f}%) | "
            f"{delta} | {status}: >= {floor:.2f}% |"
        )
        if status == "FAIL":
            failures.append(
                f"{crate['name']}: line coverage {percent:.2f}% is below {floor:.2f}%"
            )

    tracked_paths = {item["path"] for item in policy.get("modules", [])}
    ignored_prefixes = tuple(
        item["prefix"] for item in policy.get("rust_prefix_exemptions", [])
    )
    for path in current_files:
        if path.startswith(("escrow/src/", "repl-cli/src/")) and path.endswith(".rs"):
            if path not in tracked_paths and not path.startswith(ignored_prefixes):
                failures.append(f"{path}: instrumented Rust file is missing from policy")

    module_rows = []
    for item in policy.get("modules", []):
        path = item["path"]
        floor = item.get("threshold_pct")
        if floor is None:
            exemption = item["exemption"]
            module_rows.append(
                f"| `{path}` | exempt | n/a | "
                f"{exemption['reason']} (expires {exemption['expires']}) |"
            )
            continue

        report = current_files.get(path)
        baseline_report = baseline_files.get(path)
        if report is None:
            failures.append(f"{path}: thresholded module is missing from coverage report")
            module_rows.append(
                f"| `{path}` | missing | n/a | FAIL: expected >= {floor:.2f}% |"
            )
            continue

        count, covered, percent = line_metrics(report)
        baseline_pct = line_metrics(baseline_report)[2] if baseline_report else None
        delta = "n/a" if baseline_pct is None else f"{percent - baseline_pct:+.2f}%"
        status = "PASS" if count > 0 and percent >= floor else "FAIL"
        module_rows.append(
            f"| `{path}` | {covered}/{count} ({percent:.2f}%) | {delta} | "
            f"{status}: >= {floor:.2f}% |"
        )
        if status == "FAIL":
            failures.append(
                f"{path}: line coverage {percent:.2f}% is below {floor:.2f}%"
            )

    global_baseline = total_metrics(baseline)[2] if baseline else None
    global_delta = (
        "n/a"
        if global_baseline is None
        else f"{global_pct - global_baseline:+.2f}%"
    )
    global_status = (
        "PASS" if global_count > 0 and global_pct >= global_floor else "FAIL"
    )
    lines = [
        "## Coverage policy",
        "",
        f"Workspace: **{global_covered}/{global_count} lines ({global_pct:.2f}%)** "
        f"- {global_status}, floor {global_floor:.2f}%; delta vs main: {global_delta}.",
        "",
        "| Crate | Coverage | Delta vs main | Policy |",
        "| --- | ---: | ---: | --- |",
        *crate_rows,
        "",
        "| Module | Coverage | Delta vs main | Policy |",
        "| --- | ---: | ---: | --- |",
        *module_rows,
        "",
        f"Policy: [coverage-policy.md](docs/coverage-policy.md).",
    ]
    if failures:
        lines.extend(["", "### Gate failures", ""])
        lines.extend(f"- {failure}" for failure in failures)
    return "\n".join(lines) + "\n", failures


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--coverage", required=True, type=Path)
    parser.add_argument("--policy", required=True, type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()

    try:
        current = json.loads(args.coverage.read_text(encoding="utf-8"))
        policy = json.loads(args.policy.read_text(encoding="utf-8"))
        baseline = (
            json.loads(args.baseline.read_text(encoding="utf-8"))
            if args.baseline and args.baseline.is_file()
            else None
        )
    except (OSError, json.JSONDecodeError) as error:
        print(f"Coverage gate could not load input: {error}", file=sys.stderr)
        return 2

    report, failures = evaluate(current, baseline, policy)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(report, encoding="utf-8")
    print(report, end="")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
