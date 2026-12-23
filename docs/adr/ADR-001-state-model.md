# ADR-001: Escrow State Model

**Status:** Accepted  
**Date:** 2026-03-28  
**Refs:** `escrow/src/lib.rs` — `InvoiceEscrow`, `DataKey::Escrow`, lifecycle entrypoints;
[`docs/arch/state-machine.csv`](../arch/state-machine.csv)

---

## Context

The escrow needs a clear, auditable lifecycle so that state-changing entrypoints can enforce valid transitions and indexers can reconstruct history from events alone.

## Decision

Use a single `u32` status field on `InvoiceEscrow` with six values:

| Value | Name | Meaning |
|-------|------|---------|
| `0` | open | Accepting investor funding |
| `1` | funded | `funded_amount >= funding_target`; SME may withdraw or settle |
| `2` | settled | SME called `settle`; investors may claim payout |
| `3` | withdrawn | SME called `withdraw`; terminal, no settlement possible |
| `4` | cancelled | Admin cancelled open funding; investors may refund principal |
| `5` | archived | Terminal record archived after settlement, withdrawal, or cancellation |

Transitions are forward-only: `open → funded → settled/withdrawn`, `open → cancelled`, then
terminal states may move to `archived`. No entrypoint moves status backward. Investor refund
and claim actions update investor markers without changing the escrow status. The complete
status/action matrix, including exact typed errors for rejected pairs, is maintained in
[`docs/arch/state-machine.csv`](../arch/state-machine.csv) and executed by the conformance suite
in `escrow/src/tests/state_machine_conformance.rs`.

## Consequences

- Any entrypoint that reads `status` gets a consistent view within a single host function call (Soroban single-writer model).
- `settle` and `withdraw` both require `status == 1`, so they are mutually exclusive terminal paths.
- `fund` is blocked once `status != 0`, preventing post-funded contributions.
- Refund is permitted only while cancelled; repeated refunds produce typed error 144.
- Archiving is allowed only from settled, withdrawn, or cancelled, and settled escrow requires
  all investor payouts to be claimed first.
- Property test `prop_status_only_increases` enforces the monotonicity invariant across arbitrary fund amounts.

## Rejected alternatives

- **String/enum status stored as Symbol:** harder to compare in assertions and costs more storage bytes.
- **Separate boolean flags (`is_funded`, `is_settled`):** allows invalid combinations (both true); integer status is unambiguous.
