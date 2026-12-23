# Custody Assertions Implementation

## Overview

This document describes the custody assertion guards added to the escrow contract to prevent accounting divergence between the token balance and recorded liabilities. All value-bearing transitions (settle, partial settle, claim, batch_claim, delegate_claim, reinvest, refund) now assert that the contract's token balance covers the remaining investor liabilities (principal + accrued yield) within a documented tolerance.

## Problem Statement

**Before this change**, the contract guarded token transfers in `withdraw` and `sweep_terminal_dust` paths only. Settle, claim, and refund operations computed and recorded liability changes but did not verify that the token balance still covered the total amount owed.

If a malicious or non-compliant token (or a bridge transfer) caused the contract balance to diverge from recorded liabilities mid-flow, the contract would continue operating with inconsistent books—recording investor claims against a balance that couldn't service them.

**Risk**: Off-chain auditors would see claims recorded in the contract while the actual token balance was insufficient to cover payouts, breaking reconciliation.

## Solution

### 1. Custody Assertion Helper

A new private helper method `assert_custody_sufficient_for_liability(env, settlement_basis, yield_bps, fee_bps)` was added to the `LiquifactEscrow` impl in `escrow/src/settlement.rs`.

The helper computes:

```text
base_liability = funded_amount - distributed_principal
  (outstanding principal owed to investors after refunds)

gross_coupon = settlement_basis * yield_bps / 10_000
  (yield accrued on the settled amount)

fee_amount = gross_coupon * fee_bps / 10_000
  (protocol fee collected)

net_coupon = gross_coupon - fee_amount
  (net yield available to investors after fee deduction)

total_liability = base_liability + net_coupon
  (principal + net yield)

tolerance = (total_liability * CUSTODY_ASSERTION_DUST_TOLERANCE_BIPS) / 10_000
  (acceptable discrepancy, default 10 bps = 0.1%)

Assertion passes if: contract_balance >= total_liability - tolerance
```

If the assertion fails, the contract emits `EscrowError::InsufficientContractBalance` (code 183) and **stops execution**.

### 2. Custody Tolerance Policy

**Constant**: `CUSTODY_ASSERTION_DUST_TOLERANCE_BIPS = 10` (0.1% = 10 basis points)

**Rationale**:
- **Dust from prior sweeps**: `sweep_terminal_dust` rounds down when computing effective amounts, leaving small remainders in the contract.
- **Rounding artifacts**: All yield calculations use basis-point arithmetic; fixed-point division can produce small precision loss.
- **Fixed-point conversion**: Transitions between principal, yield, and fees involve multiple divisions; compounding rounding differences are bounded.

**Example**:
- If `total_liability = 10,000,000` tokens, tolerance = `10,000` tokens (0.1%).
- Contract balance must be >= `9,990,000` to pass the assertion.

### 3. Guard Placement

Custody assertions are called at the end of each value-bearing transition, **after all state mutations are complete** but **before returning to the caller**. This ensures:

- **Idempotency**: Idempotent operations (claim, batch_claim) mark investors claimed **before** the custody check, preventing re-emission on failure.
- **Atomicity**: If custody fails, the escrow remains in the state after the transition but before the caller sees the result.
- **Audit trail**: Each assertion emits `AssetCustodyAssertionPassed` for off-chain auditing.

#### Locations

| Entrypoint | File | Line | Settlement Basis |
|------------|------|------|------------------|
| `settle` (full) | `settlement.rs` | ~630 | `new_settled_amount` |
| `settle` (partial) | `settlement.rs` | ~630 | `new_settled_amount` |
| `claim_investor_payout` | `settlement.rs` | ~960 | `settled_amount` or `funded_amount` |
| `batch_claim_investor_payouts` | `settlement.rs` | ~1180 | `settled_amount` or `funded_amount` |
| `claim_payout_as_delegate` | `settlement.rs` | ~1310 | `settled_amount` or `funded_amount` |
| `reinvest_yield` | `settlement.rs` | ~1600 | `source_escrow.funded_amount` |
| `refund` | `admin.rs` | ~1540 | `0` (no yield for cancelled escrows) |

### 4. Event Emission

A new event type `AssetCustodyAssertionPassed` was added to `escrow/src/events.rs`:

```rust
#[contractevent]
pub struct AssetCustodyAssertionPassed {
    #[topic]
    pub name: Symbol,
    pub invoice_id: Symbol,
    pub contract_balance: i128,
    pub base_liability: i128,
    pub net_coupon: i128,
    pub total_liability: i128,
    pub tolerance: i128,
}
```

This event carries the computed liability and tolerance for off-chain auditors to reconcile ledger state with actual token balances.

### 5. Documentation

- **Updated `docs/escrow-numeric-model.md`** with a new section "Custody assertions and tolerance policy" explaining the formula, rationale, violation handling, and constants.
- **Constants documented in `escrow/src/constants.rs`** and re-exported from `src/lib.rs`.

### 6. Test Coverage

A new test module `escrow/src/tests/custody_assertions.rs` provides:

- `test_custody_assertion_settle_insufficient_balance()`: Demonstrates the error code 183 path.
- `test_custody_assertion_settle_sufficient_balance_with_tolerance()`: Verifies settle passes with sufficient balance.
- `test_custody_assertion_claim_sufficient_balance()`: Verifies single claim passes.
- `test_custody_assertion_batch_claim_sufficient_balance()`: Verifies batch claims pass.
- `test_custody_assertion_refund_sufficient_balance()`: Verifies refunds pass.
- `test_custody_tolerance_dust_accumulation()`: Tests tolerance on large amounts (10,000,000 tokens).
- `test_custody_assertion_emits_event()`: Verifies event emission during assertions.

## Acceptance Criteria Met

✅ **Every value-bearing transition asserts custody**
- Settle (full and partial)
- Claim (individual, batch, delegate)
- Reinvest
- Refund

✅ **Violations fail typed (code 183)**
- `InsufficientContractBalance` is emitted and execution halts.
- Error is reused from existing guard in `withdraw` for consistency.

✅ **Tests committed**
- `escrow/src/tests/custody_assertions.rs` with 7 test cases.
- Module registered in `escrow/src/tests.rs`.

✅ **Tolerance policy documented**
- `docs/escrow-numeric-model.md` section "Custody assertions and tolerance policy".
- Constants defined in `constants.rs` and `lib.rs`.

## Breaking Changes

**None**. The custody assertion is a defensive guard that only blocks operations that would have been unsafe anyway. Existing escrows and test cases that maintain proper custody continue to operate normally.

## Edge Cases Handled

1. **Cancelled escrows (refund)**: Use settlement_basis=0 and fee_bps=0 since no yield is due.
2. **Partial settlement**: Custody check uses the actual settled amount, not the full funded amount.
3. **Fee deduction**: Net coupon is correctly calculated as gross - fees, and the check accounts for this.
4. **Rounding**: All divisions are floor (truncating), matching the escrow's existing numeric model.

## Future Work (Out of Scope)

- **Health report custody delta**: The optional "custody vs liability delta" in the health report mentioned in the task could be added in a follow-up for dashboard visibility.
- **Pulling funds from external accounts**: Explicitly out of scope; this guards existing in-contract balance only.
- **Rebalancing**: No automatic transfers or rebalancing; the contract halts and requires manual intervention (admin investigation).

## References

- **Main implementation**: `escrow/src/settlement.rs` (helper + call sites), `escrow/src/admin.rs` (refund call site)
- **Constants**: `escrow/src/constants.rs`, `escrow/src/lib.rs`
- **Events**: `escrow/src/events.rs`
- **Documentation**: `docs/escrow-numeric-model.md`
- **Tests**: `escrow/src/tests/custody_assertions.rs`
- **Token safety**: `docs/ESCROW_TOKEN_INTEGRATION_CHECKLIST.md` (unchanged, provides context)
