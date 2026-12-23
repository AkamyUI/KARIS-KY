# Escrow Batch Funding: `batch_fund` (Canonical Entrypoint)

## Overview

`batch_fund` is the **canonical** batch funding entrypoint for the karis-ky escrow contract. `fund_batch` remains as a deprecated compatibility alias. Both names execute the same all-or-nothing transaction.

**Decision:** New batch funding requests should use `batch_fund`; the contract retains `fund_batch` as a deprecated alias for existing callers.

---

## ⚠ Critical: Maturity Checks Use Ledger Timestamp

**All settlement operations (`settle()` and `partial_settle()`) use the **validator-observed ledger timestamp** 
(`env.ledger().timestamp()`) to enforce maturity gates, NOT wall-clock time.** This is essential for 
off-chain tooling and operator dashboards that monitor settlement eligibility. See 
[Escrow Lifecycle — Maturity Gate](escrow-lifecycle.md#ledger-timestamp-basis-critical-for-operators) 
for complete details, boundary examples, and implications for operators integrating external systems.

---

## Quick Comparison: `fund` vs. `fund_with_commitment`

### Canonical Entrypoint
- **Name:** `batch_fund`
- **Signature:** `pub fn batch_fund(env: Env, contributions: Vec<(Address, i128)>) -> InvoiceEscrow`
- **Status:** Stable, long-term support

### Deprecated Compatibility Alias
`fund_batch` forwards directly to the canonical implementation and is deprecated:

1. It **must** be marked with the `#[deprecated]` attribute in Rust:
   ```rust
   #[deprecated(
       note = "use `batch_fund` instead"
   )]
   pub fn fund_batch(env: Env, entries: Vec<(Address, i128)>) -> InvoiceEscrow {
       Self::batch_fund(env, entries)
   }
   ```

2. The deprecation note **must** be visible to SDK codegen and documentation tools (`cargo doc`).

3. The TypeScript `fundBatch` wrapper calls the canonical `batch_fund` contract entrypoint.

---

## Semantic Specification

### Function Signature
```rust
pub fn batch_fund(env: Env, contributions: Vec<(Address, i128)>) -> InvoiceEscrow
```

### Parameters
- **`entries`:** Vector of `(Address, i128)` tuples, where:
  - First element: investor address
  - Second element: funding amount (in base units of the funding token)
  - Must be non-empty: `len() > 0` → error `EscrowError::FundingBatchEmpty`
  - Must not exceed capacity: `len() <= MAX_FUND_BATCH` (50) → error `EscrowError::FundingBatchTooLarge`

### Processing Order
Entries are processed **sequentially**, not in parallel:
1. For each `(investor, amount)` tuple (order preserved):
   - Call `investor.require_auth()` (per-investor authorization)
   - Validate and record the contribution
   - Update escrow state
   - Emit per-entry events

### Return Value
The updated [`InvoiceEscrow`] struct reflecting all entries applied.

### Events Emitted
- **Per entry:** One `EscrowFunded` event (identical to single `fund()` semantics)
- **Per entry:** One `FundReceived` event with yield/commitment details
- **Once per batch:** One `BatchFundCompleted` summary event after every entry succeeds

### Invariants Enforced

All invariants from [`LiquifactEscrow::fund`] apply to each entry:

| Invariant | Error on Violation | Notes |
|-----------|-------------------|-------|
| Amount > 0 | `FundingAmountNotPositive` | Per entry |
| Amount >= min_contribution floor | `FundingBelowMinContribution` | If floor is set |
| Escrow in open status | `EscrowNotOpenForFunding` | Per entry |
| Investor allowlisted (if gate active) | `InvestorNotAllowlisted` | Per entry |
| Investor contribution + amount ≤ max_per_investor | `InvestorContributionExceedsCap` | Per entry |
| New investor would not exceed cap | `UniqueInvestorCapReached` | Per entry |
| No arithmetic overflow | `InvestorContributionOverflow` / `FundedAmountOverflow` | Per entry |
| Legal hold not active | `LegalHoldBlocksFunding` | Checked once; blocks entire batch |

### Status Transitions

If any entry causes the escrow to transition from **open** (`status 0`) to **funded** (`status 1`):

1. **Transition point:** Recorded exactly **once**, the first time `funded_amount >= funding_target`
2. **Snapshot:** [`DataKey::FundingCloseSnapshot`] is written atomically with:
   - Total principal at transition
   - Funding target
   - Ledger timestamp
   - Ledger sequence number
3. **Remaining entries:** Continue to be processed after the transition (over-funding is allowed)
4. **Future entries:** Cannot regress the status back to open

### Atomicity & Failure Semantics

**Soroban transaction atomicity guarantee:**
- If **any** entry fails validation, the **entire batch is rolled back** without persisting any state changes.
- No "partial funding" state is ever persisted.
- If validation fails after some entries have already been applied in memory, the error is returned and the transaction atomically reverts all changes from this call.

---

## Example Usage

### Rust (Direct Contract Call)
```rust
let entries = vec![
    (investor_a_address, 30_000i128),
    (investor_b_address, 55_000i128),
    (investor_c_address, 10_000i128),
];

let result = contract.batch_fund(entries);
// All three investors funded (or entire batch reverted on first error)
```

### TypeScript (SDK Client)
```typescript
const entries: Array<[string, string]> = [
    ["GINVESTOR1...", "30000000000"],  // 3,000.0 tokens (7 decimals)
    ["GINVESTOR2...", "55000000000"],  // 5,500.0 tokens
    ["GINVESTOR3...", "10000000000"],  // 1,000.0 tokens
];

const updatedEscrow = await client.fundBatch(entries);
console.log(`Escrow status: ${updatedEscrow.status}`); // 0 or 1
```

---

## Comparison with Single Funding

### Equivalence Guarantee
A batch call with entries `[(A, x), (B, y), (C, z)]` **must** produce **identical** results to:
```
fund(A, x) → fund(B, y) → fund(C, z)
```

Specifically:
- Same per-entry events in the same order
- Same escrow state transitions
- Same funding_close snapshot timestamp (if triggered)
- Same error handling (first error aborts the batch)

### Transaction Cost Advantage
Batch funding reduces:
- Number of Soroban transactions from N (sequential) to 1 (batch)
- Ledger inclusion latency
- RPC round-trips

---

## Error Codes

| Code | Error | Trigger | Recovery |
|------|-------|---------|----------|
| `EscrowError::FundingBatchEmpty` | Batch size is 0 | `entries.is_empty()` | Provide at least one entry |
| `EscrowError::FundingBatchTooLarge` | Batch size > 50 | `entries.len() > MAX_FUND_BATCH` | Split into multiple batches |
| (Any `fund()` error) | Per-entry validation failed | See [`LiquifactEscrow::fund`] | Fix the failing entry and retry entire batch |

---

## Migration Notes

### From Multiple Sequential `fund()` Calls
If your off-chain issuance pipeline currently calls `fund()` N times in a loop:

**Before:**
```typescript
for (const [investor, amount] of investors) {
  await client.fund(investor, amount);  // N transactions
}
```

**After:**
```typescript
const entries = investors.map(([investor, amount]) => [investor, amount]);
await client.fundBatch(entries);  // 1 transaction
```

### No Breaking Changes
- Existing `fund()` and `fund_with_commitment()` entrypoints remain unchanged.
- `batch_fund` is the canonical capability; the deprecated `fund_batch` alias remains available for existing integrations.

---

## See Also

- [Escrow Lifecycle](escrow-lifecycle.md) — full state machine and transitions
- [Escrow Init Parameters](escrow-init-parameters.md) — configuring caps and constraints
- [Escrow Pro-Rata Payout](escrow-pro-rata.md) — how batch contributions affect share calculation
- Rust contract: `escrow/src/lib.rs::LiquifactEscrow::batch_fund` (canonical), `fund_batch` (deprecated alias)
- TypeScript SDK: `sdk-ts/src/client.ts::EscrowClient::fundBatch`
