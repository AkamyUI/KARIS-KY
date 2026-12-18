# Escrow Dependency Policy (`soroban-sdk` and host compatibility)

This policy defines how maintainers track, evaluate, and roll out Soroban dependency updates for
`karis-ky_escrow`.

## 1) Version pin strategy

- Pin `soroban-sdk` and related Soroban crates in `Cargo.toml` to an explicit compatible series.
- Keep `Cargo.lock` committed so CI and reviewers execute the same resolved dependency graph.
- Avoid broad, implicit upgrades in feature branches unrelated to dependency maintenance.

## 2) Update cadence

### Weekly checks (lightweight)

- Review upstream Soroban/Stellar release notes for:
  - host behavior changes
  - VM/runtime breaking changes
  - deprecations affecting contract APIs or testutils
- Run dependency audit commands and open a tracking issue for any actionable findings.

### Monthly checks (full maintenance cycle)

- Evaluate patch/minor updates for `soroban-sdk` and direct transitive risk dependencies.
- Create a dedicated dependency-update branch.
- Run full escrow validation suite (`fmt`, `clippy`, `test`, `llvm-cov` policy gate).
- Record migration impact (if any) on contract behavior, events, or storage assumptions.

## 3) Regression testing for contract upgrades

For every dependency bump candidate:

1. Run existing CI gate commands from `README.md`.
2. Re-run scenario-critical tests:
   - funding to funded transition
   - settlement and claim path
   - legal hold gating
   - dust sweep guards
3. Validate event compatibility for indexers (`docs/EVENT_SCHEMA.md` expectations).
4. Confirm no accidental storage schema drift unless intentionally planned.

If behavior changes are detected, document them in the PR and propose explicit migration/redeploy
guidance before merge.

### WASM size attribution

The CI release build attaches a `wasm-size-attribution` artifact containing Twiggy
top-symbol, dominator, and binary-diff reports. On a WASM size-gate failure or a
total size change of at least 1%, CI also adds the ten largest symbol increases
and decreases to the job summary. The comparison binary is built from the PR
base commit or the previous commit on `main`.

To reproduce the attribution locally from the repository root:

```bash
rustup target add wasm32-unknown-unknown
cargo install twiggy --version 0.8.0 --locked
cargo build --target wasm32-unknown-unknown --release -p karis_ky_escrow
python3 scripts/wasm_size_attribution.py \
  --wasm target/wasm32-unknown-unknown/release/karis_ky_escrow.wasm \
  --out-dir /tmp/wasm-size-attribution
```

For symbol deltas, build the comparison revision in a separate worktree and
pass its WASM path with `--baseline-wasm`:

```bash
git worktree add --detach /tmp/karis-wasm-baseline <base-commit>
(cd /tmp/karis-wasm-baseline && \
  cargo build --target wasm32-unknown-unknown --release -p karis_ky_escrow)
python3 scripts/wasm_size_attribution.py \
  --wasm target/wasm32-unknown-unknown/release/karis_ky_escrow.wasm \
  --baseline-wasm /tmp/karis-wasm-baseline/target/wasm32-unknown-unknown/release/karis_ky_escrow.wasm \
  --out-dir /tmp/wasm-size-attribution \
  --summary-path /tmp/wasm-size-summary.md
git worktree remove /tmp/karis-wasm-baseline
```

The generated `report.md` and `current-dominators.txt` provide actionable
function-level attribution; the summary tables use a 1% total-binary delta
threshold by default. Pass `--gate-failed` to force those tables when
reproducing a failed size gate.

## 4) Tracking upstream breaking host changes

Maintainers should track Soroban host/runtime notes as first-class input for release risk:

- Monitor upstream release notes and advisories on each weekly check.
- Flag any host-level semantic change that could affect:
  - auth boundaries
  - event shape/order assumptions
  - token call behavior and balance-delta checks
  - ledger timestamp/sequence assumptions in tests

Open a dependency-risk issue immediately when uncertain impact exists, even before code changes.

## 5) Emergency bump process (security advisory or critical regression)

When a high-severity advisory or breakage is announced:

1. Open an incident issue (`severity`, affected versions, suspected blast radius).
2. Create emergency branch (example: `hotfix/deps-soroban-<version>`).
3. Apply minimal dependency bump and lockfile update.
4. Run mandatory checks:
   - `cargo fmt --all -- --check`
   - `cargo clippy -p karis-ky_escrow -- -D warnings`
   - `cargo test -p karis-ky_escrow`
   - `cargo llvm-cov --features testutils --fail-under-lines 95 --summary-only -p karis-ky_escrow`
5. Perform merge dry-run against `upstream/main`.
6. Open PR with:
   - advisory reference
   - risk assessment
   - rollback plan
   - explicit note on token-economics assumptions remaining out of scope per
     `escrow/src/external_calls.rs`.

## 6) Scope boundaries

- This policy governs dependency update process and verification, not token-economics support
  expansion.
- Unsupported token models (fee-on-transfer/rebasing/hook behavior) remain out of scope unless
  explicitly accepted in a separate ADR and implementation PR.
