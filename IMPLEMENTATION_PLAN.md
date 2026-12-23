# Implementation Plan: #1042 & #1043

## Current State Analysis

### Task #1042: Single Source of Truth for Health Computation

**Current situation:**
- Three separate getters expose health:
  1. `check_escrow_health()` → `(u32, i64, i64)` tuple (warning_type, funded_ratio_bps, time_to_maturity_secs)
  2. `get_escrow_health_metrics()` → `EscrowHealthMetrics` struct (funding_progress_percent, days_to_maturity, unique_investor_count, average_contribution_size, estimated_yield_payout)
  3. `get_escrow_health()` → **DOES NOT EXIST** (spec mentions it, but implementation missing)

- **Implementation split**: 
  - `check_escrow_health_impl()` in `admin.rs:639` — computes health warnings
  - `get_escrow_health_metrics_impl()` in `admin.rs:699` — computes metrics independently
  - Both re-derive health state from escrow separately

**Risk**: Divergent warnings if either getter is modified independently.

**Tests** cover individual pieces but no cross-getter equivalence:
- `health_and_events.rs` — tests metrics
- `health_warnings.rs` — tests warning generation
- `health_warning_priority.rs` — tests priority logic
- `state_inconsistency.rs` — tests invariants

### Task #1043: Expand `detect_state_inconsistencies`

**Current situation:**
- Checks 10 boolean flags (see `StateInconsistencyReport` in types.rs)
- Tests in `state_inconsistency.rs` but no stable identifiers or separate admin entrypoint
- No count or remediation mapping in runbook

**Flags checked:**
1. funded_exceeds_target_stale
2. funded_positive_status_open
3. funded_zero_status_advanced
4. funders_exist_status_open
5. no_funders_advanced_status
6. snapshot_exists_not_funded
7. snapshot_missing_post_funded
8. settled_before_maturity_lock
9. invalid_funding_amounts
10. invalid_status_value

**Gap**: No stable identifiers for operator triage; no event emission from dedicated audit entrypoint.

---

## Implementation Strategy

### Phase 1: Refactor Health Computation (#1042)

**Step 1a: Create Internal Canonical Struct**
- Extend `EscrowHealthMetrics` or create `EscrowHealthSnapshot` with all computed values:
  - funding_progress_percent, days_to_maturity, unique_investor_count, average_contribution_size, estimated_yield_payout
  - **New fields**: warning_type, funded_ratio_bps, time_to_maturity_secs
  
**Step 1b: Merge `check_escrow_health_impl` and `get_escrow_health_metrics_impl`**
- Create unified `compute_escrow_health_impl()` → returns all fields
- Both getters become projections:
  - `check_escrow_health()` returns tuple from canonical struct
  - `get_escrow_health_metrics()` returns EscrowHealthMetrics from canonical struct
  
**Step 1c: Add formatted getter (optional, mentioned in spec)**
- If `get_escrow_health()` is meant to exist, add it as struct-to-string formatting

**Step 1d: Equivalence Tests**
- Matrix of escrow states:
  - Open, low funding (< 50%)
  - Near deadline (< 1 day, any funding %)
  - Funded, near maturity
  - Terminal (settled, archived, cancelled)
- Assert warning_type, ratio bps, and time values match across all three getters

### Phase 2: Expand State Inconsistency Detection (#1043)

**Step 2a: Add Stable Identifiers**
- Replace boolean flags with named enum or symbol constants:
  - "funded-exceeds-target" (overfunding before close)
  - "funded-positive-open" (positive funded but status=0)
  - "funded-zero-advanced" (zero funded but status>0)
  - "funders-exist-open" (investors exist but status=0)
  - "no-funders-advanced" (no investors but status>0)
  - "snapshot-before-funded" (close snapshot before funded state)
  - "snapshot-missing-post-funded" (no close snapshot after funded)
  - "settled-before-maturity" (settlement < maturity)
  - "invalid-amounts" (funding_target ≤ 0 or amount ≤ 0)
  - "invalid-status" (status > 4)

**Step 2b: Return Counts and Failing IDs**
- Update `StateInconsistencyReport` to include:
  - `failed_check_count: u32`
  - `failed_check_ids: Vec<Symbol>` (e.g., vec![symbol_short!("fd_exc"), ...])

**Step 2c: Dedicated Admin Audit Entrypoint**
- Create `run_state_audit(env: Env) -> StateInconsistencyReport`
- Requires admin auth
- Emits `StateInconsistenciesDetected` event with failing identifiers
- Keep `detect_state_inconsistencies()` read-only (no event emission, side-effect free)

**Step 2d: Individual Corruption Tests**
- For each check, create test that:
  - Initializes valid escrow
  - Directly corrupts storage to trigger that one check
  - Calls `detect_state_inconsistencies()` / `run_state_audit()`
  - Asserts correct identifier is flagged

**Step 2e: Documentation**
- `docs/escrow-read-api.md`: document all 10 identifiers and what they mean
- `docs/OPERATOR_RUNBOOK.md`: add section mapping identifiers to remediation:
  - funded-exceeds-target → verify status transition logic, manual state audit
  - funded-positive-open → check funding flow, may indicate incomplete fund_impl
  - funded-zero-advanced → data corruption or manual state edit
  - etc.

---

## Files to Modify

### #1042

1. **`escrow/src/types.rs`**
   - Add or extend struct for canonical health snapshot

2. **`escrow/src/admin.rs`**
   - Merge `check_escrow_health_impl` + `get_escrow_health_metrics_impl` → `compute_escrow_health_impl`
   - Update both getters to call canonical function

3. **`escrow/src/tests/health_and_events.rs`** (or new file `health_equivalence.rs`)
   - Add matrix tests for cross-getter equivalence
   - Test warning_type, ratio, time across all three surfaces

### #1043

1. **`escrow/src/types.rs`**
   - Add stable identifier symbols (optional: use Symbol or String)
   - Update `StateInconsistencyReport` with counts and failing IDs

2. **`escrow/src/admin.rs`**
   - Add `run_state_audit_impl()` with event emission
   - Refactor `detect_state_inconsistencies_impl()` to use stable identifiers

3. **`escrow/src/contract.rs`**
   - Add public `run_state_audit()` entrypoint

4. **`escrow/src/tests/state_inconsistency.rs`**
   - Add corruption tests for each of 10 checks

5. **`docs/escrow-read-api.md`** (new or existing)
   - Document all 10 identifiers

6. **`docs/OPERATOR_RUNBOOK.md`**
   - Add section on audit identifiers and remediation

---

## Implementation Order

1. Create canonical health computation (types + admin.rs)
2. Update both getters (contract.rs delegates)
3. Add health equivalence tests
4. Add state audit identifiers (types)
5. Create audit entrypoint (admin.rs + contract.rs)
6. Add corruption tests
7. Update documentation

---

## Acceptance Criteria Verification

### #1042
- [ ] Single computation path merged; `compute_escrow_health_impl()` is source of truth
- [ ] `check_escrow_health()` and `get_escrow_health_metrics()` are projections
- [ ] Equivalence tests pass for all state matrices
- [ ] All existing health tests pass (no regression)

### #1043
- [ ] 10 checks have stable identifiers
- [ ] Each check has a corruption-triggered test
- [ ] `run_state_audit()` emits event with identifiers
- [ ] `detect_state_inconsistencies()` remains read-only
- [ ] Operator runbook maps identifiers to remediation
- [ ] No storage mutation besides event in audit entrypoint

