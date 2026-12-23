# Escrow State Machine

The lifecycle status is stored as a `u32` on `InvoiceEscrow`. Legal lifecycle edges and
the exact typed errors for rejected status/action pairs are recorded in the machine-readable
[status/action matrix](state-machine.csv). The matrix is checked by
`state_machine_conformance.rs` for all 6 statuses and all 27 listed actions.

```mermaid
stateDiagram-v2
    [*] --> OPEN
    OPEN --> FUNDED : fund / batch_fund reaches target
    OPEN --> FUNDED : partial_settle closes funding
    OPEN --> CANCELLED : cancel_funding
    FUNDED --> SETTLED : settle
    FUNDED --> WITHDRAWN : withdraw
    SETTLED --> ARCHIVED : archive after claims
    WITHDRAWN --> ARCHIVED : archive
    CANCELLED --> ARCHIVED : archive
    CANCELLED --> CANCELLED : refund investor principal
    ARCHIVED --> ARCHIVED : archive is idempotent
```

## Status values

| Code | Status | Meaning |
|---:|---|---|
| 0 | `open` | Accepting contributions and open-state configuration changes |
| 1 | `funded` | Funding target reached; eligible for settlement or SME withdrawal |
| 2 | `settled` | Settled; investors may claim payouts |
| 3 | `withdrawn` | SME withdrew liquidity; terminal |
| 4 | `cancelled` | Funding cancelled; investors may refund principal |
| 5 | `archived` | Archived terminal record; read-only except idempotent archive and dust sweep |

Investor claims and refunds update investor-level markers; they do not move the escrow
status. Refunds are valid only in status 4. A repeated refund fails with typed error 144,
`InvestorAlreadyRefunded`; an address without a contribution or refund marker fails with
typed error 143, `NoContributionToRefund`.

The funded-to-archived route passes through a terminal path: `funded → withdrawn → archived`,
or `funded → settled → claimed → archived`. Archiving a settled escrow with unclaimed payouts
fails with `ArchiveBlockedByUnclaimedPayouts`. A cancelled escrow can be archived without
changing status back to open; after archival its refund entrypoint is closed.

## Status gate policy

`docs/arch/state-machine.csv` is the canonical row for every status/action pair. The conformance
test asserts matrix completeness and invokes each disallowed action against an escrow with that
status, checking the precise contract error code. It separately walks the reachable settlement,
refund, and archival paths end to end.

Non-status preconditions still apply to matrix entries marked `allowed`: authorization, maturity,
funding/claim balances, legal holds, and per-investor eligibility may reject an otherwise
status-valid call.
