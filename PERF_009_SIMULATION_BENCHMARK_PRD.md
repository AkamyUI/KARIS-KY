# PERF-009 — Scalable Simulation Lifecycle Benchmark

## Status and scope

The staged benchmark runs deterministic, in-process Soroban simulations of the real
fund → settle → claim lifecycle. It does not send load to a live network. The matrix
is 10, 100, 256, and 512 distinct investors, with per-investor funding caps, a
two-level yield tier table, commitment-based funding, and legal holds toggled
between lifecycle stages.

The benchmark lives alongside the simulation integration tests in
`escrow/tests/simulation.rs`. It is ignored in the default test run because the 512
investor stage is intentionally more expensive. CI invokes it explicitly.

## Running locally

From the repository root:

```sh
cargo test -p karis_ky_escrow --test simulation simulation_load_benchmark -- --ignored --exact --nocapture
```

By default this writes `target/perf/simulation-benchmark.csv`. To write a committed
measurement instead:

```sh
PERF_CSV_OUTPUT=docs/perf/simulation-benchmark.csv \
  cargo test -p karis_ky_escrow --test simulation simulation_load_benchmark -- --ignored --exact --nocapture
```

The seed is `42` for each stage. A fresh `Env` starts its test address generator in
a deterministic state; the benchmark advances it by `seed % 64` addresses before
creating the contract and investors. Investor creation order is stable. This seed
scheme is for reproducible test identities, not cryptographic randomness.

## Scenario mix and lifecycle

Each stage uses a fresh environment and follows the same setup:

1. Initialize an escrow whose funding target is `investor_count × 1,000,000`.
2. Enable `max_unique_investors` at the stage count and `max_per_investor` at the
   exact contribution amount.
3. Configure tiers at 100 seconds / 900 bps and 300 seconds / 1,000 bps; each
   investor uses `fund_with_commitment` with a 300-second commitment.
4. Fund each distinct investor once. Advance the ledger past maturity.
5. Toggle a legal hold on and off between funding and settlement, then settle.
6. Toggle a legal hold on and off between settlement and claims, then claim once
   for each investor.

Hold administration and setup are excluded from the three measured phases. No
operation is attempted while a hold is active.

## Metrics and CSV schema

The CSV has one row per investor count and the following columns:

| Columns | Definition |
|---|---|
| `seed` | Fixed deterministic address-generator offset (`42`). |
| `investor_count` | Distinct investors funded and subsequently claimed. |
| `scenario_mix` | Enabled options: `caps_on+tiers_on+holds_interposed`. |
| `<phase>_elapsed_us` | Wall-clock microseconds for the phase; informational only and never thresholded. |
| `<phase>_cpu_instructions` | Sum of Soroban budget CPU costs reported for entrypoint calls in the phase. |
| `<phase>_memory_bytes` | Sum of Soroban budget memory costs reported for entrypoint calls in the phase. |
| `<phase>_ledger_entries_before` | Contract instance, persistent, and temporary storage entry count immediately before the phase. |
| `<phase>_ledger_entries_after` | Same count immediately after the phase. |
| `<phase>_ledger_entries_delta` | After minus before; negative values are permitted if an entry is removed. |

`<phase>` is one of `funding`, `settle`, or `claims`. Funding and claims aggregate
per-call costs from `Env::cost_estimate().budget()`, which reports the last
top-level invocation; this avoids assuming that the budget accumulates between
calls. Storage enumeration and setup are outside each phase's CPU/memory and
wall-clock measurements.

## CI thresholds

Only deterministic CPU budget measurements are gated. Wall-clock time and storage
footprint are reported for comparison, not gated. The phase ceilings are:

| Phase | Maximum CPU instructions | Basis |
|---|---:|---|
| Funding | `investor_count × 5,000,000` | 500M ceiling for the existing 100-investor funding baseline, expressed per investor. |
| Settle | `50,000,000` | Fixed ceiling, matching the prior settle baseline proposal; settlement should not scale with investor count. |
| Full claim cycle | `investor_count × 12,500,000` | Prior 20-investor claim-cycle ceiling expressed per claim. |

The runner writes the complete CSV before asserting these ceilings, so a failed
threshold still leaves measurements for diagnosis. Assertion messages include the
actual cost, stage size, and limit.

CI uploads `simulation-benchmark` as a 90-day artifact and appends a rendered
metrics table to the GitHub Actions job summary. The table displays wall time,
CPU instructions, final ledger entry counts, seed, and scenario mix for each
stage.
