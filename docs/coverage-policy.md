# Coverage policy

CI measures Rust line coverage with `cargo llvm-cov`. The workspace-wide
minimum is **95%**. Every active module with a numeric floor must also meet its
own threshold; passing the workspace total does not excuse a module regression.
The machine-readable source of truth is
[`scripts/coverage_thresholds.json`](../scripts/coverage_thresholds.json).

## Thresholds and exemptions

| Scope | Threshold | Coverage policy |
| --- | ---: | --- |
| Workspace total | 95% | Enforced for all measured Rust production code. |
| `karis_ky_escrow` crate | 95% | Enforced, in addition to the escrow module floors. |
| `repl-cli` crate | 95% | Enforced over non-exempt Rust sources; `main.rs` is excluded from this subtotal but remains in the workspace total. |
| `escrow/src/admin.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/attestations.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/constants.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/contract.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/errors.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/events.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/external_calls.rs` | 95% | Enforced. |
| `escrow/src/funding.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/legal_hold.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/lib.rs` | 95% | Enforced. |
| `escrow/src/settlement.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/sharding.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/storage.rs` | Exempt | Not in active module graph; expires 2027-06-30. |
| `escrow/src/test_allowlist_tests.rs` | Exempt | Test-only module; excluded from production coverage; expires 2027-06-30. |
| `escrow/src/tests.rs` | Exempt | Test-only module; excluded from production coverage; expires 2027-06-30. |
| `escrow/src/types.rs` | Exempt | Data-only declarations; expires 2027-06-30. |
| `escrow/src/validation.rs` | 95% | Enforced. |
| `escrow/src/tests/**` | Exempt | Test scaffolding excluded from production coverage; expires 2027-06-30. |
| `repl-cli/src/main.rs` | Exempt | Process entrypoint needs CLI-level branch coverage; expires 2027-06-30. |
| `repl-cli/src/repl.rs` | 95% | Enforced. |
| `repl-cli/src/**/*.js` | Exempt | JavaScript is not measured by `cargo llvm-cov`; expires 2027-06-30. |
| `scripts/**/*.py` | Exempt | Python tooling uses focused tests, not LLVM coverage; expires 2027-06-30. |
| `scripts/**/*.sh` | Exempt | Shell tooling is not measured by `cargo llvm-cov`; expires 2027-06-30. |

Every exemption has a reason and expiry in the policy file. Expired or
incomplete exemptions fail the gate. Rust files under the tracked source roots
that are added without a policy entry also fail, so new modules cannot silently
avoid review.

The global floor remains in force for all measured lines, including lines in
modules with a per-module exemption. The exemptions waive only the individual
module floor; they do not hide measured code from the workspace total.

## Reports and regression handling

On every pull request and `main`/release-branch push, CI runs the same PR-fast test selection
documented in [`TEST_RUNNER_GUIDE.md`](../TEST_RUNNER_GUIDE.md) and generates:

- `cov.json`, used for enforcement and per-file comparison;
- `coverage-html/`, the browsable HTML report;
- `coverage-summary.md`, the gate result and per-module delta versus the most
  recent successful `main` coverage artifact.

The `coverage-report-fast` artifact is uploaded for 30 days, including when coverage
generation or enforcement fails. The coverage job summary links to the run's
artifact page. When a baseline artifact is not available, deltas are reported
as `n/a`; this does not disable any threshold. A separate workflow downloads
only this report artifact and updates a sticky PR comment with per-file deltas.
It does not check out or execute pull-request code.

A below-floor module, an unlisted instrumented Rust module, an expired
exemption, or a workspace total below 95% fails the coverage job. The synthetic
regression test `python3 scripts/test_coverage_gate.py` demonstrates that a
module below its floor fails even when the workspace total still passes.

Python coverage-gate tests run in CI. Python script line-coverage measurement
and JavaScript coverage remain explicitly exempt until their recorded expiry.
