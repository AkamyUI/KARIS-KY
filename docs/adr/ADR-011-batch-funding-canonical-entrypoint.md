# ADR-011: Canonical Batch Funding Entrypoint

**Status:** Accepted  
**Date:** 2026-02-10  
**Refs:** `escrow/src/lib.rs::LiquifactEscrow::batch_fund`, `sdk-ts/src/client.ts::EscrowClient::fundBatch`, `docs/escrow-fund-parameters.md`

---

## Context

The escrow contract supports batch funding to reduce transaction overhead during primary issuance workflows. Early iterations explored multiple naming schemes:

1. **`fund_batch`** (legacy compatibility entrypoint)
2. **`batch_fund`** (canonical entrypoint)

Both naming approaches serve the same semantic function: submit multiple `(investor, amount)` tuples in a single atomic call. The existence of two parallel names or implementations risks:

- **Implementation drift:** Code paths diverge over time, leading to correctness bugs or inconsistent behavior.
- **SDK consumer confusion:** Which method should production integrations use?
- **Maintenance burden:** Two implementations double review, testing, and upgrade complexity.

## Decision

**`batch_fund` is the canonical batch funding entrypoint.**

- **Canonical implementation:** New batch funding requests must use `batch_fund`.
- **No duplication:** Any future naming variant must:
  1. Never exist as a parallel implementation with separate logic.
  2. The legacy `fund_batch` entrypoint is marked `#[deprecated]` and directs callers to `batch_fund`.
  3. It forwards directly to `batch_fund` without reimplementing validation or state mutations.
- **SDK alignment:** The TypeScript client exposes `fundBatch()`, which calls the canonical `batch_fund` entrypoint.

## Rationale

1. **Semantic clarity:** Batch funding is a single capability, not a choice between variants. One canonical name prevents naming ambiguity.

2. **Testing efficiency:** One implementation path means test suites are smaller and more effective. Equivalence testing (batch vs. sequential) is more tractable.

3. **Compatibility:** Existing callers of `fund_batch` continue to work through a deprecated forwarding alias.

4. **Naming convention:** `batch_fund` is the established contract entrypoint used by the SDK wrapper.

## Implementation

### Rust Contract
- `pub fn batch_fund(env: Env, contributions: Vec<(Address, i128)>) -> InvoiceEscrow` is the **canonical** entrypoint.
- `fund_batch` is a deprecated forwarding alias:
  ```rust
  #[deprecated(
      note = "Use batch_fund instead."
  )]
  pub fn fund_batch(env: Env, entries: Vec<(Address, i128)>) -> InvoiceEscrow {
      Self::batch_fund(env, entries)
  }
  ```
- Rustdoc documents all-or-nothing behavior for both entrypoints.

### TypeScript SDK
- `async fundBatch(entries, source?)` is the batch funding method exposed by `EscrowClient`.
- JSDoc clarifies it calls the canonical `batch_fund` entrypoint.
- No `batchFund()` or other variants are exposed.

### Documentation
- `docs/escrow-fund-parameters.md` documents `batch_fund` as canonical and `fund_batch` as a deprecated alias.
- Module-level rustdoc in `lib.rs` documents atomicity and the compatibility alias.

## Acceptance Criteria

✓ One canonical batch entrypoint (`batch_fund`) is used by new callers; `fund_batch` forwards to it.
✓ Rustdoc for both batch entrypoints documents all-or-nothing behavior.
✓ TypeScript client exposes only `fundBatch()` (not `batchFund`).  
✓ Documentation clearly states the deprecation policy for future variants.  
✓ `cargo doc --no-deps` produces no broken intra-doc links (when Rust toolchain is available).  
✓ All existing tests pass without modification.

## Related Decisions

- [ADR-002: Authorization Boundaries](ADR-002-auth-boundaries.md) — `batch_fund` enforces per-investor auth for each entry.
- [Escrow Lifecycle](../escrow-lifecycle.md) § Batch funding — semantics and state transitions.
- [Escrow Fund Parameters](../escrow-fund-parameters.md) — comprehensive parameter specification and deprecation policy.
