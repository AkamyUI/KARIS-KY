# ADR-006: Treasury Dust Sweep and Token Safety

**Status:** Accepted  
**Date:** 2026-03-28  
**Updated:** 2026-12-22 — decimals-aware sweep ceiling  
**Refs:** `escrow/src/lib.rs` — `sweep_terminal_dust`, `dust_sweep_ceiling_for_decimals`, `refund`, `DataKey::FundingToken`, `DataKey::Treasury`, `DataKey::DistributedPrincipal`, `DataKey::TokenMetadataCache`; `escrow/src/external_calls.rs` — `transfer_funding_token_with_balance_checks`

---

## Context

After settlement or withdrawal, small residual token balances (rounding dust, stray transfers) may remain in the contract. A recovery path is needed that cannot be abused to drain live principal.

The original design relied on off-chain reconciliation to ensure sweeps only touched true dust. This left an on-chain gap: nothing prevented the treasury from sweeping tokens that were still owed to unredeemed investors in a cancelled escrow.

## Decision

`sweep_terminal_dust(amount)` transfers `min(amount, balance, sweep_ceiling)` of the bound funding token to the immutable treasury address. Guards:

1. `status` must be `2` (settled), `3` (withdrawn), or `4` (cancelled) — open/funded escrows are rejected.
2. `amount <= sweep_ceiling` — caps blast radius per call. The ceiling is **decimals-aware** (see below) and never exceeds the absolute backstop `MAX_DUST_SWEEP_AMOUNT` (100,000,000 base units).
3. Legal hold blocks the sweep.
4. Treasury auth required.
5. **Liability floor:** the sweep is rejected if it would reduce the contract balance below outstanding investor liabilities.

### Decimals-aware sweep ceiling

A raw integer ceiling is either trivial or dangerously loose depending on the funding
token's decimals. The effective ceiling is therefore computed from the cached token
metadata (`DataKey::TokenMetadataCache`, written at `init` and refreshable via
`revalidate_token_cache`):

```text
policy_ceiling    = 10^decimals / 1000          (integer division; 0.1% of one whole token)
effective_ceiling = min(max(policy_ceiling, 1), MAX_DUST_SWEEP_AMOUNT)
```

- `DUST_SWEEP_POLICY_DIVISOR = 1_000`.
- `10^decimals` is computed with `i128::checked_pow`. If it overflows (`decimals >= 39`),
  the ceiling falls back to `MAX_DUST_SWEEP_AMOUNT`.
- Low decimals that yield `0` under integer division are clamped to `1` base unit so a
  positive sweep stays possible.
- When `TokenMetadataCache` is absent (legacy instances), the absolute backstop
  `MAX_DUST_SWEEP_AMOUNT` applies.
- The result is always in `1..=MAX_DUST_SWEEP_AMOUNT`; no overflow or bypass is possible.

Numeric examples:

| Asset | Decimals | `policy_ceiling` | Effective ceiling | Human-readable |
|---|---|---|---|---|
| Stellar USDC | 7 | 10,000 | 10,000 | 0.001 USDC |
| 6-decimal token | 6 | 1,000 | 1,000 | 0.001 token |
| 3-decimal token | 3 | 1 | 1 | 0.001 token |
| 0-decimal asset | 0 | 0 → clamp | 1 | 1 base unit |
| 12-decimal token | 12 | 1,000,000,000 | 100,000,000 (backstop) | 0.0001 token |
| 39+ decimals (overflow) | ≥ 39 | overflow → backstop | 100,000,000 (backstop) | backstop |

Rejection code remains [`EscrowError::SweepAmountExceedsMax`] (code 32).

### Liability floor invariant

The floor only applies in **cancelled (status 4)** escrows, where `refund` is the on-chain redemption path. In settled (2) and withdrawn (3) states, disbursement is off-chain and `distributed_principal` stays `0`, so the floor is not applicable.

```
outstanding = funded_amount - distributed_principal
assert balance - sweep_amt >= outstanding   [only when status == 4]
```

`DataKey::DistributedPrincipal` is a running total incremented atomically by `refund` each time an investor's principal is returned. This makes the invariant computable on-chain without iterating over all investor addresses.

- In a **settled** or **withdrawn** escrow, `funded_amount` reflects the total principal committed. If the integration has not yet disbursed principal off-chain, `distributed_principal` remains `0` and `outstanding == funded_amount`. The sweep is blocked until the balance genuinely exceeds liabilities.
- In a **cancelled** escrow, each `refund` call increments `distributed_principal`, reducing `outstanding`. Once all investors are refunded, `outstanding == 0` and any remaining balance is true dust.

All token transfers go through `external_calls::transfer_funding_token_with_balance_checks`, which:
- Records sender and recipient balances before the transfer.
- Calls `token.transfer`.
- Asserts sender decreased by exactly `amount` and recipient increased by exactly `amount`.

This catches fee-on-transfer tokens and malicious implementations at the host boundary (safe failure via panic).

`MAX_DUST_SWEEP_AMOUNT` is a compile-time absolute backstop. It is never exceeded, even
when a hostile or very small/large decimal value is cached.

## Consequences

- Only the configured SEP-41 funding token can be swept; other assets sent to the contract are untouched.
- Soroban does not allow classic EVM-style synchronous reentrancy, but the pre/post balance check still catches non-standard token economics.
- `DataKey::DistributedPrincipal` is an additive key (absent ⇒ `0`), backward-compatible per ADR-007.
- Integrations that custody principal on-chain must keep token balances reconciled with `funded_amount`. The liability floor now enforces this on-chain for the cancelled-state refund path.
- Operators should call `revalidate_token_cache()` if the token contract's decimals change; the sweep ceiling follows the cached value. Legacy instances without a cache keep the old backstop behaviour.
- For settled/withdrawn escrows where disbursement is off-chain, the floor does not apply and dust sweeps work as before.

## Rejected alternatives

- **Unrestricted sweep in any state:** would allow draining live principal as "dust."
- **No balance delta check:** would silently accept fee-on-transfer tokens and produce incorrect accounting.
- **Admin auth on sweep instead of treasury:** admin and treasury are separate roles by design; conflating them reduces separation of concerns.
- **Iterate all investor contributions to compute outstanding:** unbounded gas cost; the `DistributedPrincipal` counter achieves the same result in O(1).

## Test Coverage

Liability floor tests live in `escrow/src/tests/external_calls.rs`:

| Test name | What it checks | Expected result |
|-----------|---------------|-----------------|
| `sweep_liability_floor_allows_true_dust_after_all_refunded` | All refunded → outstanding = 0, dust swept | Passes |
| `sweep_liability_floor_blocks_sweep_when_investor_not_yet_refunded` | No refunds, balance = outstanding | Panics |
| `sweep_liability_floor_allows_sweep_of_excess_above_outstanding` | Partial refund, sweep only the surplus | Passes |
| `sweep_liability_floor_blocks_sweep_that_would_eat_into_outstanding` | Sweep exceeds surplus | Panics |
| `sweep_liability_floor_zero_funded_amount_allows_sweep` | Cancelled before any funding, stray tokens | Passes |
| `distributed_principal_accumulates_across_multiple_refunds` | Counter increments correctly per refund | Passes |

Decimals-aware ceiling tests live in `escrow/src/tests/dust_sweep_ceiling.rs`:

| Test name | What it checks | Expected result |
|---|---|---|
| `ceiling_typical_stellar_decimals` | 7 / 6 / 3 decimals map to 10,000 / 1,000 / 1 | Passes |
| `ceiling_low_decimals_clamp_to_one_unit` | 0–2 decimals clamp to 1 | Passes |
| `ceiling_high_and_hostile_decimals_clamp_to_backstop` | 12, 38, 39, 255, u32::MAX clamp to backstop | Passes |
| `ceiling_is_always_positive_and_bounded` | Result always in `1..=MAX_DUST_SWEEP_AMOUNT` | Passes |
| `sweep_accepts_exact_ceiling_and_rejects_ceiling_plus_one_for_7_decimals` | Boundary at ceiling and ceiling+1 | Passes / typed error 32 |
| `sweep_accepts_exact_ceiling_and_rejects_ceiling_plus_one_for_6_decimals` | Boundary at ceiling and ceiling+1 | Passes / typed error 32 |
| `sweep_zero_decimal_token_uses_minimum_one_unit_ceiling` | Hostile 0 decimals | Passes / typed error 32 |
| `sweep_huge_decimal_token_uses_absolute_backstop` | Hostile 50 decimals | Passes / typed error 32 |
| `sweep_without_cached_metadata_falls_back_to_backstop` | Legacy instance without cache | Passes |
| `revalidated_cache_updates_ceiling` | Cache refresh updates ceiling | Passes |

Balance-delta invariant tests live in `escrow/src/tests/external_calls_mocked.rs`:

| Test name | What it checks | Expected result |
|-----------|---------------|-----------------|
| `test_fee_on_transfer_token_rejected` | 1% fee token under-credits recipient | Panics |
| `test_balance_delta_conservation_with_standard_token` | Normal token, happy path | Passes |
| `test_zero_amount_rejected` | amount = 0 | Panics |
| `test_negative_amount_rejected` | amount = -50 | Panics |
| `test_insufficient_balance_rejected` | sender has 500, tries to send 1000 | Panics |
| `test_balance_delta_invariants_with_large_transfers` | Very large amount, no overflow | Passes |
| `test_balance_delta_invariants_with_multiple_recipients` | Two sequential transfers | Passes |

**Core invariant:** value is always conserved exactly, or the call panics. There is no partial-credit success path.
