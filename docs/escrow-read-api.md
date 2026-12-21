# Escrow Read API & State Audit Reference

This document describes all read-only endpoints and state audit identifiers for the LiquifactEscrow contract.

---

## Table of Contents

1. [Health Metrics Getters](#health-metrics-getters)
2. [State Audit API](#state-audit-api)
3. [State Inconsistency Identifiers](#state-inconsistency-identifiers)
4. [Remediation & Operator Actions](#remediation--operator-actions)

---

## Health Metrics Getters

### Single Source of Truth

As of schema v7+, all health computation is derived from a single canonical function: `compute_escrow_health_impl()`. Three public getters provide projections over this computation:

#### 1. `check_escrow_health()` → `(u32, i64, i64)`

**Returns:** `(warning_type, funded_ratio_bps, time_to_maturity_secs)`

**Purpose:** Fast health check for indexers and dashboards that need warning signals.

**Semantics:**
- **warning_type** (u32):
  - `4001`: Low funding ratio (`funded_ratio_bps < 5000`, i.e., < 50%)
  - `4002`: Close to maturity (`0 <= time_to_maturity_secs < 86400`, i.e., < 1 day) with healthy funding (>= 50%)
  - `4003`: Past maturity (`time_to_maturity_secs < 0`) + open (`status == 0`) + underfunded
  - `0`: No warning (healthy escrow)

- **funded_ratio_bps** (i64): Basis points of `funded_amount / funding_target`. Clamped to `i64::MAX` on overflow; returns `10000` if `funding_target == 0`.

- **time_to_maturity_secs** (i64): Seconds until maturity (negative if past maturity). Returns `i64::MAX` if `maturity == 0` (no lock).

**Authorization:** None — pure read.

**Use cases:**
- Real-time risk dashboards
- Automated alert triggers
- Off-chain monitoring systems

---

#### 2. `get_escrow_health_metrics()` → `EscrowHealthMetrics`

**Returns:** Struct with fields:
- `funding_progress_percent: u32` — `(funded_amount * 100) / funding_target`, floored, capped at 100%
- `days_to_maturity: i64` — `time_to_maturity_secs / 86400`, negative if past maturity, 0 if no lock
- `unique_investor_count: u32` — Number of distinct investors who have contributed
- `average_contribution_size: i128` — `funded_amount / unique_investor_count`, or 0 if no investors
- `estimated_yield_payout: i128` — Flat coupon on the whole `funded_amount`: `(funded_amount * yield_bps) / 10000`

**Authorization:** None — pure read.

**Use cases:**
- Dashboard KPI cards
- Summary reports
- Investor communication

---

#### 3. `get_escrow_summary()` → `EscrowSummary`

**Returns:** Comprehensive snapshot combining multiple read-only values in a single host invocation:
- Full `InvoiceEscrow` state
- Legal hold status and reason
- Funding close snapshot (if present)
- Unique funder count
- Allowlist status
- Schema version
- Attestation metadata
- And more

**Authorization:** None — pure read.

**Use cases:**
- Atomic snapshot for compliance reporting
- Archival before upgrade
- Detailed audit trails

---

### Equivalence Guarantee

All three getters (`check_escrow_health`, `get_escrow_health_metrics`, and any formatted getter) derive from the same canonical computation. This guarantees:

- **Same warning types** across all surfaces
- **Same basis point ratios** for funding health
- **Same time values** (seconds and days)
- **No divergent alerts** to different risk consumers

Tests in `escrow/src/tests/health_equivalence.rs` assert this equivalence across a matrix of escrow states (open low funding, near deadline, funded near maturity, terminal).

---

## State Audit API

### Read-Only Getter (No Side Effects)

#### `detect_state_inconsistencies()` → `StateInconsistencyReport`

**Purpose:** Scan for logical invariant violations in escrow state.

**Returns:** `StateInconsistencyReport` with:
- 10 boolean flags (one per invariant check)
- `failed_check_count: u32` — Number of violations detected
- `failed_check_identifiers: Vec<Symbol>` — Machine-readable stable identifiers for failed checks (empty if no violations)

**Authorization:** None — pure read.

**Side effects:** None. This getter does not emit events or mutate state.

**Use cases:**
- Routine health checks (no auth required, safe to call frequently)
- Off-chain indexing and audit trails
- Diagnostic queries during incident response

---

### Admin Audit Entrypoint (With Event Emission)

#### `run_state_audit()` → `StateInconsistencyReport`

**Purpose:** Admin-initiated audit that emits a [`StateInconsistenciesDetected`] event with stable identifiers.

**Returns:** Same `StateInconsistencyReport` as `detect_state_inconsistencies()`.

**Authorization:** Requires admin signing.

**Side effects:**
- **Emits** `StateInconsistenciesDetected` event if any inconsistencies are detected
- Event includes:
  - `invoice_id` for filtering and triage
  - `report` with all 10 flags, count, and identifiers
  - Timestamp via event metadata

**Use cases:**
- Scheduled compliance audits (e.g., daily, weekly)
- Operator-initiated incident investigation
- Governance-triggered state verification
- Generating audit trails for SOC 2 / compliance reporting

---

## State Inconsistency Identifiers

Each of the 10 logical invariant checks has a stable 6–7 character symbol identifier, suitable for machine-readable operator runbooks and remediation mappings.

| Identifier | Check | Condition | Severity |
|-----------|-------|-----------|----------|
| **fd_exc** | funded_exceeds_target_stale | `funded_amount > funding_target` AND `status == 0` (open) | Medium | 
| **fd_pos** | funded_positive_status_open | `funded_amount > 0` AND `status == 0` (open) | Low |
| **fd_zero** | funded_zero_status_advanced | `funded_amount == 0` AND `status >= 1` (funded/settled/etc.) | Medium |
| **fn_ex** | funders_exist_status_open | `unique_funder_count > 0` AND `status == 0` (open) | Low |
| **fn_no** | no_funders_advanced_status | `unique_funder_count == 0` AND `status >= 1` (funded/settled/etc.) | High |
| **sn_pre** | snapshot_exists_not_funded | Funding close snapshot exists AND `status < 1` (not funded) | Medium |
| **sn_mis** | snapshot_missing_post_funded | No funding close snapshot AND `status >= 2` (settled) | High |
| **st_pre** | settled_before_maturity_lock | `status == 2` (settled) AND `maturity > 0` AND `ledger_timestamp < maturity` | Critical |
| **inv_am** | invalid_funding_amounts | `funding_target <= 0` OR `amount <= 0` | Critical |
| **inv_st** | invalid_status_value | `status > 4` (outside valid range 0–4) | Critical |

---

## Remediation & Operator Actions

### Critical Issues (Immediate Investigation Required)

#### **st_pre** — Settled Before Maturity Lock
- **Cause:** Escrow progressed to settled state before the configured maturity deadline.
- **Likely scenario:** Manual state edit or contract bug (settlement was checked before maturity was enforced).
- **Action:**
  1. Retrieve the escrow creation timestamp and maturity from `get_escrow_summary()`.
  2. Verify contract code path for settlement (see `settlement.rs::settle_impl`).
  3. If legitimate (e.g., admin override in future upgrade), no action needed.
  4. If accidental, escalate to governance for state reversal investigation.
- **Prevention:** Test suite includes settlement-before-maturity detection (see `tests/settlement.rs`).

#### **fn_no** — No Funders but Status Advanced
- **Cause:** Escrow has no recorded investors (`unique_funder_count == 0`) but has entered a post-open state (`status >= 1`).
- **Likely scenario:** Investor records purged, or initialization logic did not increment unique funder count.
- **Action:**
  1. Cross-check against `InvestorFundingRecord` history (if available via SDK).
  2. Verify `funding_amount > 0` (if true, investors existed but records were lost).
  3. If `funded_amount == 0`, this is consistent; check if status advancement was accidental.
  4. Contact governance if records were corrupted.

#### **sn_mis** — Missing Funding Close Snapshot
- **Cause:** Escrow progressed to settled state (`status >= 2`) without a `FundingCloseSnapshot`.
- **Likely scenario:** Funding close did not emit the snapshot (e.g., contract version mismatch).
- **Action:**
  1. Retrieve `get_escrow_summary()` to confirm `funding_close_snapshot` is `None`.
  2. Check contract schema version (likely v < 3, before snapshots were introduced).
  3. If schema v3+, this indicates data loss; escalate for investigation.
  4. If pre-v3, no action (snapshots did not exist then).
- **Prevention:** Additive snapshots in v3+ mean old instances can safely upgrade (defaults to None).

#### **inv_am** — Invalid Funding Amounts
- **Cause:** `funding_target <= 0` or `amount <= 0` in stored `InvoiceEscrow`.
- **Likely scenario:** Data corruption or manual storage edit.
- **Action:**
  1. Retrieve `get_escrow_summary()` and examine `escrow.funding_target` and `escrow.amount`.
  2. These fields are immutable after init; corruption suggests a storage layer issue.
  3. Escalate to infrastructure/governance immediately.
- **Prevention:** Init-time validation (see `init.rs`) ensures positive amounts; post-init occurrence is a red flag.

#### **inv_st** — Invalid Status Value
- **Cause:** `status > 4` (outside the range [0, 1, 2, 3, 4]).
- **Likely scenario:** Manual storage edit or contract memory corruption.
- **Action:**
  1. Retrieve `get_escrow_summary()` and examine `escrow.status`.
  2. Valid statuses: 0 (open), 1 (funded), 2 (settled), 3 (withdrawn), 4 (cancelled), 5 (archived).
  3. If status > 5 or unrecognized, escalate to governance.
- **Prevention:** All contract state transitions explicitly set status to known values.

---

### Medium Issues (Investigation & Potential Remediation)

#### **fd_exc** — Funded Exceeds Target (Still Open)
- **Cause:** `funded_amount > funding_target` while `status == 0` (open).
- **Likely scenario:** Escrow auto-advances to funded state when funding target is met; this flag indicates the status update may have failed or been skipped.
- **Action:**
  1. Check if SME initiated settlement immediately after reaching target.
  2. If yes, manually advance status to 1 (funded) and re-run audit.
  3. If no, this is an anomaly; verify funding flow in `funding.rs`.
- **Remediation:** Admin can call `settle()` to close the escrow if fully funded.

#### **sn_pre** — Snapshot Exists But Not Funded
- **Cause:** A `FundingCloseSnapshot` exists while `status < 1` (escrow still open).
- **Likely scenario:** Snapshot was created prematurely, or status was reset (unusual).
- **Action:**
  1. Verify funding flow logic (snapshots are created when status transitions to funded).
  2. If status was manually reset, re-advance to funded and snapshot state will be consistent.
  3. This is typically benign (extra data, not data loss).

#### **fd_zero** — Zero Funded but Status Advanced
- **Cause:** `funded_amount == 0` but `status >= 1` (funded or beyond).
- **Likely scenario:** Escrow advanced state without investors, or investor balances were refunded before settlement (unusual).
- **Action:**
  1. Check if escrow is in `archived` state (expected for empty escrows).
  2. If in `funded` or `settled`, this may indicate incomplete funding or admin intervention.
  3. Verify investor claim records to ensure no missing payouts.

---

### Low Issues (Monitoring, Usually Harmless)

#### **fd_pos** — Positive Funding While Open
- **Cause:** `funded_amount > 0` while `status == 0` (open).
- **Likely scenario:** Normal during the funding phase before the target is met; not an error.
- **Action:** No action required. This is expected behavior. Flag it as a data quality observation, not an error.

#### **fn_ex** — Funders Exist While Open
- **Cause:** `unique_funder_count > 0` while `status == 0` (open).
- **Likely scenario:** Normal during the funding phase.
- **Action:** No action required. This is expected behavior during active fundraising.

---

## Summary Table: Expected State Transitions

| Status | funded_amount | unique_funder_count | snapshot | Expected? | Anomaly? |
|--------|---------------|---------------------|----------|-----------|----------|
| 0 (open) | 0 | 0 | None | Yes | No |
| 0 (open) | > 0, < target | > 0 | None | Yes | No |
| 0 (open) | >= target | > 0 | None | **No** | Yes (auto-advance) |
| 1 (funded) | >= target | > 0 | Some | Yes | No |
| 2 (settled) | >= target | > 0 | Some | Yes | No |
| 3 (withdrawn) | >= target | > 0 | Some | Yes | No |
| 4 (cancelled) | varies | varies | varies | Yes (depends) | No |
| 5 (archived) | varies | varies | varies | Yes | No |

---

## Testing & Validation

### Equivalence Tests

File: `escrow/src/tests/health_equivalence.rs`

Tests assert that `check_escrow_health()`, `get_escrow_health_metrics()`, and any formatted getter derive identical health signals across:
- Open, low funding (< 50%)
- Near deadline (< 1 day)
- Funded, near maturity
- Terminal states (settled, archived, cancelled)

Each test verifies:
- Identical warning type
- Identical basis point ratio
- Identical time values (seconds and days)

### State Audit Tests

File: `escrow/src/tests/state_inconsistency_stable_ids.rs`

Tests verify:
- Each identifier is stable (short symbol, 6–7 chars)
- Identifiers are present for failed checks
- Failed check count matches identifier list length
- `detect_state_inconsistencies()` is read-only (no events)
- `run_state_audit()` emits events (admin-only)

---

## Related Documentation

- [ADR-008: Escrow Health Warning System](adr/ADR-008-escrow-health-warnings.md) — Warning type definitions and priority ordering
- [OPERATOR_RUNBOOK.md](OPERATOR_RUNBOOK.md) § State Audit Identifiers — Operator decision trees and remediation
- [escrow-health-alerting.md](escrow-health-alerting.md) — Backend webhook integration for health warnings
- Rust source: `escrow/src/admin.rs` (`compute_escrow_health_impl`, `detect_state_inconsistencies_impl`, `run_state_audit_impl`)

