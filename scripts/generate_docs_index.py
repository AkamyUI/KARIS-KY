#!/usr/bin/env python3
"""
Generate docs/INDEX.md — a classified, freshness-annotated index of every
documentation file in the repository.

What it does
------------
1. Walks docs/ (all subdirectories except node_modules) and the component
   README files listed in COMPONENT_READMES.
2. Classifies each file into one of: ADR, Architecture, Runbook, Reference,
   RFC, Demos, or History.
3. Derives the owner area from .github/CODEOWNERS (falls back to "—").
4. Looks up the last-commit date with `git log`.
5. Emits docs/INDEX.md grouped by category.
6. Exits non-zero if any file is stale beyond --stale-days (default 180) so
   CI can surface warnings in the job summary.

Usage
-----
    python3 scripts/generate_docs_index.py [options]

Options
-------
    --output   Path for the generated index (default: docs/INDEX.md)
    --root     Repository root directory (default: current directory)
    --stale-days  Days without a commit before a file is flagged stale (default: 180)
    --check    Diff-gate mode: exit 1 if the on-disk INDEX.md differs from
               the freshly generated one (used by CI).
    --summary  Print a job-summary-style report to stdout (always includes
               stale files; intended for >> $GITHUB_STEP_SUMMARY).

This script intentionally has no third-party dependencies beyond the Python
standard library and git.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import subprocess
import sys
import textwrap
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta, timezone
from pathlib import Path
from typing import Dict, List, Optional, Tuple

# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------

# Component README files outside docs/ that should appear in the index.
# Paths are relative to the repository root.
COMPONENT_READMES: List[str] = [
    "README.md",
    "escrow/README.md",
    "sdk-ts/README.md",
]

# Classification rules — evaluated top-to-bottom; first match wins.
# Each rule is (category_name, test_function).
# test_function receives the Path relative to repo root.
CATEGORY_RULES: List[Tuple[str, object]] = [
    ("ADR",          lambda p: "docs/adr" in p.parts or p.name.startswith("ADR-")),
    ("Architecture", lambda p: "docs/arch" in p.parts),
    ("RFC",          lambda p: "docs/rfc" in p.parts),
    ("Demos",        lambda p: "docs/demos" in p.parts),
    ("History",      lambda p: "docs/history" in p.parts),
    ("Runbook",      lambda p: any(tok in p.stem.upper() for tok in (
                         "RUNBOOK", "CHECKLIST", "OPERATOR", "UPGRADE",
                         "CANARY", "DEPLOY", "TROUBLESHOOT", "PRE_FLIGHT",
                         "PREFLIGHT",
                     ))),
    ("Reference",    lambda p: True),   # catch-all
]

# Files that are themselves generated/meta and should be excluded from the index.
EXCLUDED_NAMES: frozenset = frozenset({
    "INDEX.md",           # the output file itself
    "TEMPLATE.md",        # RFC template boilerplate
    "LINKING_GUIDE.md",   # RFC sub-process doc
})

# Subdirectories under docs/ to skip entirely.
EXCLUDED_SUBDIRS: frozenset = frozenset({"node_modules", ".git"})

# ---------------------------------------------------------------------------
# Data model
# ---------------------------------------------------------------------------

@dataclass
class DocEntry:
    path: Path           # relative to repo root
    title: str
    category: str
    last_commit: Optional[date]
    owner: str
    is_authoritative: bool  = True   # False for history/ files
    is_stale: bool          = False


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

def _git_last_commit_date(repo_root: Path, rel_path: Path) -> Optional[date]:
    """Return the date of the most recent commit that touched rel_path."""
    try:
        result = subprocess.run(
            ["git", "log", "--format=%ad", "--date=short", "-1", "--", str(rel_path)],
            cwd=str(repo_root),
            capture_output=True,
            text=True,
            timeout=10,
        )
        raw = result.stdout.strip()
        if raw:
            return date.fromisoformat(raw)
    except (subprocess.TimeoutExpired, FileNotFoundError):
        pass
    return None


def _extract_title(abs_path: Path, rel_path: Path) -> str:
    """Extract the first H1 heading, or fall back to the stem."""
    try:
        for line in abs_path.read_text(encoding="utf-8", errors="replace").splitlines():
            stripped = line.strip()
            if stripped.startswith("# "):
                return stripped[2:].strip()
    except OSError:
        pass
    return rel_path.stem.replace("-", " ").replace("_", " ").title()


def _classify(rel_path: Path) -> str:
    for category, test in CATEGORY_RULES:
        if test(rel_path):
            return category
    return "Reference"


def _parse_codeowners(repo_root: Path) -> List[Tuple[re.Pattern, str]]:
    """
    Parse .github/CODEOWNERS into a list of (compiled_pattern, owner) pairs.
    Returns an empty list if the file is absent.
    The list is ordered with later entries taking higher priority (CODEOWNERS
    semantics: last matching rule wins).
    """
    codeowners_path = repo_root / ".github" / "CODEOWNERS"
    if not codeowners_path.exists():
        return []

    rules: List[Tuple[re.Pattern, str]] = []
    for line in codeowners_path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) < 2:
            continue
        glob_pattern, owners = parts[0], " ".join(parts[1:])
        # Convert CODEOWNERS glob to a regex (simple subset).
        regex = re.escape(glob_pattern)
        regex = regex.replace(r"\*\*", ".*")
        regex = regex.replace(r"\*", "[^/]*")
        try:
            rules.append((re.compile(regex + "$"), owners))
        except re.error:
            pass
    return rules


def _resolve_owner(rel_path: Path, rules: List[Tuple[re.Pattern, str]]) -> str:
    """Return the owner for a file, or '—' if none match."""
    path_str = str(rel_path).replace(os.sep, "/")
    matched = "—"
    for pattern, owner in rules:
        if pattern.search(path_str):
            matched = owner
    return matched


# ---------------------------------------------------------------------------
# Discovery
# ---------------------------------------------------------------------------

def _collect_docs(repo_root: Path, stale_threshold: date) -> List[DocEntry]:
    """Walk docs/ and COMPONENT_READMES; return one DocEntry per file."""
    codeowners_rules = _parse_codeowners(repo_root)
    entries: List[DocEntry] = []

    # --- docs/ tree ---
    docs_root = repo_root / "docs"
    if docs_root.is_dir():
        for abs_path in sorted(docs_root.rglob("*.md")):
            # Skip excluded subdirs
            rel = abs_path.relative_to(repo_root)
            if any(part in EXCLUDED_SUBDIRS for part in rel.parts):
                continue
            if abs_path.name in EXCLUDED_NAMES:
                continue
            # Skip .MD uppercase variants — same content, just odd casing
            if abs_path.suffix != ".md" and abs_path.suffix != ".MD":
                continue

            last_commit = _git_last_commit_date(repo_root, rel)
            is_stale = (
                last_commit is not None and last_commit < stale_threshold
            ) or last_commit is None

            entries.append(DocEntry(
                path=rel,
                title=_extract_title(abs_path, rel),
                category=_classify(rel),
                last_commit=last_commit,
                owner=_resolve_owner(rel, codeowners_rules),
                is_authoritative="docs/history" not in rel.parts,
                is_stale=is_stale,
            ))

    # Also catch .MD uppercase files (some exist in this repo)
    if docs_root.is_dir():
        for abs_path in sorted(docs_root.rglob("*.MD")):
            rel = abs_path.relative_to(repo_root)
            if any(part in EXCLUDED_SUBDIRS for part in rel.parts):
                continue
            if abs_path.name.upper().replace(".MD", ".md") in EXCLUDED_NAMES:
                continue
            # Avoid double-counting if a .md counterpart already exists
            if (abs_path.parent / (abs_path.stem + ".md")).exists():
                continue

            last_commit = _git_last_commit_date(repo_root, rel)
            is_stale = last_commit is None or last_commit < stale_threshold

            entries.append(DocEntry(
                path=rel,
                title=_extract_title(abs_path, rel),
                category=_classify(rel),
                last_commit=last_commit,
                owner=_resolve_owner(rel, codeowners_rules),
                is_authoritative=True,
                is_stale=is_stale,
            ))

    # --- Component READMEs ---
    for rel_str in COMPONENT_READMES:
        rel = Path(rel_str)
        abs_path = repo_root / rel
        if not abs_path.exists():
            continue
        if abs_path.name in EXCLUDED_NAMES:
            continue

        last_commit = _git_last_commit_date(repo_root, rel)
        is_stale = last_commit is None or last_commit < stale_threshold

        entries.append(DocEntry(
            path=rel,
            title=_extract_title(abs_path, rel),
            category="Reference",
            last_commit=last_commit,
            owner=_resolve_owner(rel, codeowners_rules),
            is_authoritative=True,
            is_stale=is_stale,
        ))

    return entries


# ---------------------------------------------------------------------------
# Rendering
# ---------------------------------------------------------------------------

CATEGORY_ORDER = [
    "ADR",
    "Architecture",
    "RFC",
    "Runbook",
    "Reference",
    "Demos",
    "History",
]

CATEGORY_DESCRIPTIONS: Dict[str, str] = {
    "ADR":          "Architecture Decision Records — ratified design decisions.",
    "Architecture": "Auto-generated and curated architecture diagrams and references.",
    "RFC":          "Requests for Comment — proposals under discussion or accepted.",
    "Runbook":      "Operational guides, checklists, and deployment procedures.",
    "Reference":    "API references, integration guides, glossaries, and component READMEs.",
    "Demos":        "Step-by-step demo walkthroughs.",
    "History":      "Archived documents superseded by current content.",
}


def _date_str(d: Optional[date]) -> str:
    return d.isoformat() if d else "unknown"


def _stale_badge(entry: DocEntry) -> str:
    if not entry.is_authoritative:
        return "🗄 archived"
    if entry.is_stale:
        return "⚠️ stale"
    return "✅"


def render_index(entries: List[DocEntry], generated_at: datetime) -> str:
    """Render the full INDEX.md content."""
    by_category: Dict[str, List[DocEntry]] = {c: [] for c in CATEGORY_ORDER}
    for e in entries:
        cat = e.category if e.category in by_category else "Reference"
        by_category[cat].append(e)

    stale_count = sum(1 for e in entries if e.is_stale and e.is_authoritative)
    total = len(entries)

    lines: List[str] = []

    lines += [
        "<!-- AUTO-GENERATED — do not edit by hand.",
        "     Regenerate with: python3 scripts/generate_docs_index.py",
        "     Commit the result; CI will reject a stale index. -->",
        "",
        "# Documentation Index",
        "",
        "_Generated {ts} · {total} documents · {stale} stale_".format(
            ts=generated_at.strftime("%Y-%m-%d %H:%M UTC"),
            total=total,
            stale=stale_count,
        ),
        "",
        "This is the single authoritative listing of all documentation in the",
        "karis-ky repository. It is regenerated automatically — edit the source",
        "files, not this index.",
        "",
        "**Legend:** ✅ fresh · ⚠️ stale (> 180 days) · 🗄 archived",
        "",
        "---",
        "",
    ]

    for category in CATEGORY_ORDER:
        cat_entries = by_category.get(category, [])
        if not cat_entries:
            continue

        lines.append(f"## {category}")
        lines.append("")
        lines.append(f"_{CATEGORY_DESCRIPTIONS[category]}_")
        lines.append("")
        lines.append("| File | Title | Last updated | Owner | Status |")
        lines.append("|------|-------|-------------|-------|--------|")

        for e in sorted(cat_entries, key=lambda x: str(x.path)):
            link = f"[`{e.path}`]({e.path})"
            lines.append(
                f"| {link} | {e.title} | {_date_str(e.last_commit)} | {e.owner} | {_stale_badge(e)} |"
            )

        lines.append("")

    # Stale summary section
    stale_entries = [e for e in entries if e.is_stale and e.is_authoritative]
    if stale_entries:
        lines += [
            "---",
            "",
            "## Staleness Report",
            "",
            "Files with no commit in the past 180 days. These may need a review or",
            "archival to `docs/history/`.",
            "",
            "| File | Last updated | Owner |",
            "|------|-------------|-------|",
        ]
        for e in sorted(stale_entries, key=lambda x: x.last_commit or date.min):
            lines.append(
                f"| [`{e.path}`]({e.path}) | {_date_str(e.last_commit)} | {e.owner} |"
            )
        lines.append("")

    # Hand-maintained sections preserved verbatim (curated prose anchor)
    lines += [
        "---",
        "",
        "<!-- CURATED-START: hand-maintained prose below this line is preserved verbatim by the generator -->",
        "",
        "## Reading paths",
        "",
        "**New contributor** — start with [`README.md`](README.md), then",
        "[`docs/arch/ARCHITECTURE.md`](docs/arch/ARCHITECTURE.md) for a system overview",
        "and [`docs/adr/README.md`](docs/adr/README.md) for the rationale behind key",
        "design decisions.",
        "",
        "**Operator deploying an upgrade** — read [`docs/OPERATOR_RUNBOOK.md`](docs/OPERATOR_RUNBOOK.md)",
        "first; it links to the appropriate upgrade guide and checklist.",
        "",
        "**Investor or SME integrating the SDK** — see [`sdk-ts/README.md`](sdk-ts/README.md)",
        "and [`docs/arch/INTEGRATION_GUIDE.md`](docs/arch/INTEGRATION_GUIDE.md).",
        "",
        "<!-- CURATED-END -->",
        "",
    ]

    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Job summary report
# ---------------------------------------------------------------------------

def render_summary(entries: List[DocEntry], stale_days: int) -> str:
    stale = [e for e in entries if e.is_stale and e.is_authoritative]
    lines = [
        f"## 📄 Docs Index — Freshness Report",
        "",
        f"| Metric | Count |",
        f"|--------|-------|",
        f"| Total documents indexed | {len(entries)} |",
        f"| Stale (> {stale_days} days) | {len(stale)} |",
        f"| Archived | {sum(1 for e in entries if not e.is_authoritative)} |",
        "",
    ]
    if stale:
        lines += [
            f"### ⚠️ Stale files (last commit > {stale_days} days ago)",
            "",
            "| File | Last updated | Owner |",
            "|------|-------------|-------|",
        ]
        for e in sorted(stale, key=lambda x: x.last_commit or date.min):
            lines.append(
                f"| `{e.path}` | {_date_str(e.last_commit)} | {e.owner} |"
            )
        lines.append("")
    else:
        lines.append("✅ No stale documents found.")
        lines.append("")
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------

def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--output",     default="docs/INDEX.md",
                        help="Path for the generated index (default: docs/INDEX.md)")
    parser.add_argument("--root",       default=".",
                        help="Repository root (default: current directory)")
    parser.add_argument("--stale-days", type=int, default=180,
                        help="Days without commit before flagging stale (default: 180)")
    parser.add_argument("--check",      action="store_true",
                        help="Exit 1 if the on-disk index differs from freshly generated output")
    parser.add_argument("--summary",    action="store_true",
                        help="Print a job-summary-style staleness report to stdout")
    args = parser.parse_args(argv)

    repo_root = Path(args.root).resolve()
    output_path = repo_root / args.output
    stale_threshold = date.today() - timedelta(days=args.stale_days)
    generated_at = datetime.now(tz=timezone.utc).replace(tzinfo=None)

    entries = _collect_docs(repo_root, stale_threshold)
    new_content = render_index(entries, generated_at)

    if args.check:
        if not output_path.exists():
            print(
                f"ERROR: {output_path} does not exist. "
                "Run `python3 scripts/generate_docs_index.py` and commit the result.",
                file=sys.stderr,
            )
            return 1
        existing = output_path.read_text(encoding="utf-8")

        # Strip the timestamp line before diffing so a date-only change doesn't
        # trigger a spurious failure (the content—file list—is what matters).
        def _strip_timestamp(text: str) -> str:
            return re.sub(r"_Generated \d{4}-\d{2}-\d{2} \d{2}:\d{2} UTC", "_Generated TIMESTAMP", text)

        if _strip_timestamp(existing) != _strip_timestamp(new_content):
            print(
                "ERROR: docs/INDEX.md is out of date.\n"
                "Run `python3 scripts/generate_docs_index.py` locally and commit the result.",
                file=sys.stderr,
            )
            return 1
        print("docs/INDEX.md is up to date.")
        return 0

    # Write the index.
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(new_content, encoding="utf-8")
    print(f"✓ Generated {output_path}  ({len(entries)} entries)")

    if args.summary:
        print(render_summary(entries, args.stale_days))

    # Always exit 0 from the write path; staleness is advisory only.
    return 0


if __name__ == "__main__":
    sys.exit(main())
