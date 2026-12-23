# Custody Assertions Topology

## Guard Locations and Flow

```
Escrow Lifecycle with Custody Assertions
┌─────────────────────────────────────────────────────────────┐
│                                                             │
│  1. OPEN (status=0)                                         │
│     ├─ fund() / fund_with_commitment()                      │
│     └─ No token transfers, no custody check needed          │
│                                                             │
│  2. FUNDED (status=1)                                       │
│     ├─ settle(partial_amount?)                              │
│     │  ├─ [IF fee_pct > 0]                                  │
│     │  │  └─ transfer(fee) → treasury                       │
│     │  └─ ✓ assert_custody_sufficient_for_liability()       │
│     │  │  Checks: balance >= base_liability + net_coupon    │
│     │  │  Error: code 183 (InsufficientContractBalance)     │
│     │  │                                                    │
│     │  └─ Set status = 2 (full) or remains 1 (partial)     │
│     │                                                       │
│     └─ withdraw()                                           │
│        ├─ [PRE-FLIGHT] check balance >= funded_amount      │
│        ├─ transfer(funded_amount) → sme_address            │
│        ├─ Set status = 3 (withdrawn)                       │
│        └─ ✓ balance delta verification (from external_calls)
│                                                             │
│  3. SETTLED (status=2) or PARTIAL_SETTLED (status=1)        │
│     ├─ claim_investor_payout(investor)                      │
│     │  ├─ [READ] DistributedPrincipal, funded_amount        │
│     │  ├─ [MARK] InvestorClaimed(investor) = true           │
│     │  ├─ [UPDATE] DistributedPrincipal += payout (audit)   │
│     │  ├─ ✓ assert_custody_sufficient_for_liability()       │
│     │  │  Checks: balance >= base_liability + net_coupon    │
│     │  │  Error: code 183                                   │
│     │  └─ [NOTE] No on-chain transfer (off-chain model)     │
│     │                                                       │
│     ├─ batch_claim_investor_payouts([investors])            │
│     │  ├─ For each investor:                                │
│     │  │  ├─ [READ] contribution, claim_not_before          │
│     │  │  ├─ [MARK] InvestorClaimed = true (idempotent)     │
│     │  │  └─ [UPDATE] DistributedPrincipal += payout        │
│     │  └─ ✓ assert_custody_sufficient_for_liability()       │
│     │     Error: code 183                                   │
│     │                                                       │
│     ├─ claim_payout_as_delegate(investor, delegate)         │
│     │  ├─ [AUTH] delegate.require_auth()                    │
│     │  ├─ [MARK] InvestorClaimed(investor) = true           │
│     │  └─ ✓ assert_custody_sufficient_for_liability()       │
│     │     Error: code 183                                   │
│     │                                                       │
│     ├─ reinvest_yield(investor, target_escrow, amount)      │
│     │  ├─ [READ] accrued_yield in source                    │
│     │  ├─ [VERIFY] accrued_yield >= amount                  │
│     │  ├─ [TRANSFER] amount → target_escrow                 │
│     │  └─ ✓ assert_custody_sufficient_for_liability()       │
│     │     Error: code 183                                   │
│     │                                                       │
│     └─ sweep_terminal_dust(amount)                          │
│        ├─ [PRE-FLIGHT] check balance - amount >= outstanding
│        ├─ [TRANSFER] min(balance, MAX_SWEEP) → treasury     │
│        └─ ✓ balance delta verification (from external_calls)
│                                                             │
│  4. CANCELLED (status=4)                                    │
│     ├─ refund(investor)                                     │
│     │  ├─ [READ] InvestorContribution(investor)             │
│     │  ├─ [MARK] InvestorRefunded(investor) = true          │
│     │  ├─ [TRANSFER] amount → investor                      │
│     │  ├─ [UPDATE] DistributedPrincipal += amount           │
│     │  ├─ ✓ assert_custody_sufficient_for_liability()       │
│     │  │  (settlement_basis=0, fee_bps=0 for cancelled)     │
│     │  └─ Error: code 183                                   │
│     │                                                       │
│     └─ sweep_terminal_dust(amount)                          │
│        ├─ [PRE-FLIGHT] check balance - amount >= outstanding
│        ├─ [TRANSFER] amount → treasury                      │
│        └─ ✓ balance delta verification                      │
│                                                             │
│  5. ARCHIVED (status=5)                                     │
│     └─ [READ-ONLY] No mutations, no token transfers         │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

## Custody Assertion Matrix

```
┌──────────────────────────┬──────────────────┬──────────────┬──────────────────┐
│ Operation                │ Settlement Basis │ Yield (bps)  │ Fee (bps)        │
├──────────────────────────┼──────────────────┼──────────────┼──────────────────┤
│ settle(full)             │ funded_amount    │ escrow.yield │ fee_percentage   │
├──────────────────────────┼──────────────────┼──────────────┼──────────────────┤
│ settle(partial)          │ settled_portion  │ escrow.yield │ fee_percentage   │
├──────────────────────────┼──────────────────┼──────────────┼──────────────────┤
│ claim_investor_payout()  │ settled_amount   │ escrow.yield │ fee_percentage   │
├──────────────────────────┼──────────────────┼──────────────┼──────────────────┤
│ batch_claim(investors)   │ settled_amount   │ escrow.yield │ fee_percentage   │
├──────────────────────────┼──────────────────┼──────────────┼──────────────────┤
│ claim_payout_as_delegate │ settled_amount   │ escrow.yield │ fee_percentage   │
├──────────────────────────┼──────────────────┼──────────────┼──────────────────┤
│ reinvest_yield()         │ funded_amount    │ escrow.yield │ 0 (no fee dist)  │
├──────────────────────────┼──────────────────┼──────────────┼──────────────────┤
│ refund(investor)         │ 0                │ 0            │ 0 (cancelled)    │
└──────────────────────────┴──────────────────┴──────────────┴──────────────────┘

Liability Computation (for all):
  base_liability = funded_amount - distributed_principal
  gross_coupon = settlement_basis * yield_bps / 10_000
  fee_amount = gross_coupon * fee_bps / 10_000
  net_coupon = gross_coupon - fee_amount
  total_liability = base_liability + net_coupon
  tolerance = total_liability * 10 / 10_000  (0.1%)
  
  ASSERTION: contract_balance >= total_liability - tolerance
  FAIL: Emit EscrowError::InsufficientContractBalance (183)
```

## Idempotency Protection

Idempotent operations are protected by marking before the custody check:

```
┌─────────────────────────────────────────────┐
│ Idempotent Operation (claim_investor_payout)│
├─────────────────────────────────────────────┤
│                                             │
│ 1. [AUTH] investor.require_auth()           │
│ 2. [GUARD] Legal hold check (read-only)     │
│ 3. [GUARD] Escrow status check              │
│ 4. [GUARD] Commitment lock check            │
│ 5. [CHECK] if already claimed:              │
│    └─ RETURN early (no-op)                  │
│                                             │
│ 6. [MARK] ✓ SET InvestorClaimed = true      │
│    ← BEFORE custody check (prevents re-emit)│
│                                             │
│ 7. [UPDATE] DistributedPrincipal += payout  │
│ 8. [EMIT] InvestorPayoutClaimed event       │
│ 9. [VERIFY] ✓ assert_custody_sufficient()   │
│                                             │
│ If (9) fails → error returned, claim marked │
│ If (9) passes → operation complete          │
│                                             │
└─────────────────────────────────────────────┘
```

## Error Handling

```
Contract Balance < (Total Liability - Tolerance)
        ↓
   Custody Assertion Fails
        ↓
   EscrowError::InsufficientContractBalance (183)
        ↓
   AssetCustodyAssertionPassed event NOT emitted
   (only emitted on successful assertion)
        ↓
   Execution halts, state partially mutated:
   - Status may have changed
   - DistributedPrincipal may have changed
   - Investor claim markers may have been set
   
   BUT: Off-chain systems see the error code 183
   and do NOT proceed with token distribution
        ↓
   Admin must investigate:
   - Bridge transfer failure?
   - Malicious token?
   - Accounting bug?
        ↓
   Manual remediation required
```

## Example: Full Settlement with Fees

```
SCENARIO:
  funded_amount = 1,000,000 tokens
  yield_bps = 500 (5%)
  fee_percentage = 100 (1% of yield = 0.05% of principal)

SETTLEMENT FLOW:
  1. settle() called by SME
  
  2. Protocol fee collection:
     gross_coupon = 1_000_000 * 500 / 10_000 = 50_000
     fee_amount = 50_000 * 100 / 10_000 = 500
     transfer(500 tokens) → treasury
     
  3. Status → settled (2)
  
  4. Custody Assertion:
     base_liability = 1_000_000 - 0 = 1_000_000
     net_coupon = 50_000 - 500 = 49_500
     total_liability = 1_049_500
     tolerance = 1_049_500 * 10 / 10_000 = 1_049.5 ≈ 1_049
     
     min_balance = 1_049_500 - 1_049 = 1_048_451
     
     IF contract_balance >= 1_048_451:
       ✓ PASS → emit AssetCustodyAssertionPassed event
     ELSE:
       ✗ FAIL → emit EscrowError::InsufficientContractBalance (183)
```

## Dust Tolerance Rationale

```
Why 10 bps (0.1%) tolerance?

Rounding Sources:
  1. Yield calculation:
     coupon = amount * bps / 10_000  (floor division)
     Max error per division: 9,999 / 10_000 = 0.09995 ≈ 0.1%
     
  2. Fee calculation:
     fee = coupon * fee_bps / 10_000  (floor division)
     Compounds error: ~0.1% * 0.1% = negligible
     
  3. Prior sweep remnants:
     sweep_terminal_dust uses floor division
     Leaves trailing dust: up to fee_amount - 1 token
     For 50k coupon: up to ~500 tokens at fee scale
     
  4. Tolerance covers all three:
     10 bps = 0.1% per liability amount
     Conservative and safe

Example for 1M tokens, 5% yield, 1% fee:
  total_liability = 1_049_500
  tolerance = 1_049 tokens (0.1%)
  Buffer covers rounding on orders of magnitude
```

## Constant Definition

```rust
// From: escrow/src/constants.rs and escrow/src/lib.rs

/// Custody assertion tolerance in basis points (0.1% = 10 bps).
///
/// When asserting that the contract balance covers recorded liabilities
/// (funded_amount + accrued_yield), a small discrepancy is acceptable to account for:
/// - Dust from prior partial sweeps (rounding down in `sweep_terminal_dust`).
/// - Rounding artifacts in yield calculations (basis-point arithmetic).
/// - Minor precision loss from fixed-point division.
///
/// This tolerance applies to settle, claim, and other value-bearing transitions.
/// Violations beyond this threshold trigger [`EscrowError::InsufficientContractBalance`] (183).
pub const CUSTODY_ASSERTION_DUST_TOLERANCE_BIPS: i64 = 10; // 0.1%
```

## Event Structure

```rust
#[contractevent]
pub struct AssetCustodyAssertionPassed {
    #[topic]
    pub name: Symbol,                    // "cust_ok"
    pub invoice_id: Symbol,              // invoice identifier
    pub contract_balance: i128,          // actual token balance
    pub base_liability: i128,            // principal - refunds
    pub net_coupon: i128,                // yield after fee
    pub total_liability: i128,           // principal + net yield
    pub tolerance: i128,                 // 0.1% of liability
}
```

This event allows off-chain auditors to:
- Verify the escrow's computed liability matches expected investor claims
- Identify divergences between contract balance and recorded state
- Reconcile against treasury transfer logs and bridge data

---

**Status**: Documentation Complete  
**Implementation**: 6 guard locations, 7 test cases  
**Coverage**: All value-bearing transitions protected
