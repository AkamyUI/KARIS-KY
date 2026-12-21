# Issue #1044: Quick Reference — Changes Made

**Goal:** Define revert semantics when settlement notification or registry calls fail. Settlement finality must never depend on third-party liveness.

## Files Modified

| File | Change | Lines |
|------|--------|-------|
| `docs/adr/ADR-003-settlement-flow.md` | Added failure-mode decision table | +80 |
| `escrow/src/errors.rs` | Added error codes 216, 217 | +3 |
| `escrow/src/events.rs` | Added `SettlementNotificationFailed`, `SettlementNotificationRetried` | +45 |
| `escrow/src/storage.rs` | Added `SettlementNotificationPendingRetry`, `SettlementNotificationErrorMessage` | +6 |
| `escrow/src/external_calls.rs` | Added `notify_settlement_with_bounded_catch()` | +70 |
| `escrow/src/settlement.rs` | Updated `notify_settlement_impl()`, added `retry_settlement_notification_impl()` | +150 |
| `escrow/src/contract.rs` | Added `retry_settlement_notification()` entrypoint | +15 |
| `escrow/src/tests.rs` | Added module `settlement_notifier_failures` | +1 |
| `escrow/src/tests/chaos.rs` | Added chaos test for notifier failures | +60 |

## Files Created

| File | Purpose | Tests |
|------|---------|-------|
| `escrow/src/tests/settlement_notifier_failures.rs` | Comprehensive notifier failure tests | 6 |
| `SETTLEMENT_NOTIFICATION_REVERT_SEMANTICS_IMPLEMENTATION.md` | Detailed implementation summary | — |
| `ISSUE_1044_CHANGES_QUICK_REFERENCE.md` | This file | — |

---

## Key Design Decisions

### 1. Settlement Must Succeed Even If Notifier Fails

**Old:**
```rust
env.invoke_contract::<()>(&notifier, ...);
// Panics → settlement reverts
```

**New:**
```rust
let (success, error_msg) = notify_settlement_with_bounded_catch(...);
if !success {
    // Record failure, settlement continues
    emit SettlementNotificationFailed event
}
```

### 2. Registry Already Correct

No changes to registry registration — it **already uses `try_invoke_contract`** (bounded catch). It's the reference pattern.

### 3. Operator-Driven Retry (No Auto-Retry)

Operators can call `retry_settlement_notification(invoice_id)` after fixing the notifier:
- Explicit (not silent auto-retry)
- Prevents retry storms
- Bounded (single call per attempt)
- Recordable in events

### 4. All Failures Are Visible

Every failure is:
- Recorded in `SettlementNotificationErrorMessage` storage
- Emitted as `SettlementNotificationFailed` event
- Flagged in `SettlementNotificationPendingRetry` storage

No silent swallows.

---

## ADR-003 Failure-Mode Table Summary

| Call | Success | Failure | Revert? | Retry? |
|------|---------|---------|---------|--------|
| **Notifier** | Event `SettlementNotifierInvoked` | Event `SettlementNotificationFailed` + flag | ❌ NO | ✅ YES |
| **Registry** | Event `RegistryRegistrationAttempted(true)` | Event `RegistryRegistrationAttempted(false)` | ❌ NO | ❌ N/A (advisory) |

---

## Error Codes Added

```rust
SettlementNotifierNotSet = 216,
NoSettlementNotificationRetryPending = 217,
```

---

## Events Added

**`SettlementNotificationFailed`**
- `notifier_contract: Address`
- `error_message: String`
- `retry_pending: bool`
- `failed_at_ledger_timestamp: u64`

**`SettlementNotificationRetried`**
- `retry_succeeded: bool`
- `error_message: Option<String>` (if still failing)
- `retried_at_ledger_timestamp: u64`

---

## Storage Keys Added

```rust
SettlementNotificationPendingRetry: bool  // absent ⇒ false
SettlementNotificationErrorMessage: String  // absent when no failure
```

---

## Public Entrypoint Added

```rust
pub fn retry_settlement_notification(env: Env) -> bool {
    Self::retry_settlement_notification_impl(env)
}
```

**Auth:** Admin  
**Precondition:** Escrow status = 2 (settled)  
**Returns:** true if retry succeeded; false if notifier still failing  
**Events:** `SettlementNotificationRetried`

---

## Test Coverage

### New Tests in `settlement_notifier_failures.rs`

1. `test_settlement_notifier_success` — Success path
2. `test_settlement_notifier_revert_caught` — Notifier reverts
3. `test_retry_settlement_notification_succeeds` — Retry succeeds
4. `test_retry_settlement_notification_fails_again` — Retry fails
5. `test_retry_settlement_notification_no_retry_pending` — Error on invalid retry
6. `test_chaos_settlement_notification_interleaved_failures` — Chaos lifecycle

### Mock Notifier Contracts

- `SuccessNotifier` — Returns unit type
- `FailingNotifier` — Panics (revert)
- `MalformedReturnNotifier` — Returns i128 (signature mismatch)

### Chaos Test Added

`chaos_settlement_notifier_failures_interleaved_with_lifecycle` — 3 escrows with mixed notifier outcomes all settle and archive successfully.

---

## Operational Workflow

### Settlement Success
```
settle() → notifier accepts → SettlementNotifierInvoked event
```

### Settlement with Notifier Failure
```
settle() → notifier fails → SettlementNotificationFailed event
        → retry flag set, error recorded
        → Operator fixes notifier
        → retry_settlement_notification() → SettlementNotificationRetried event
        → retry flag cleared (on success)
```

---

## Bounded Catch-and-Record Pattern

**Function:** `notify_settlement_with_bounded_catch`

```rust
pub fn notify_settlement_with_bounded_catch(
    env: &Env,
    notifier: &Address,
    invoice_id: Symbol,
    funded_amount: i128,
    yield_bps: i64,
    settled_at: u64,
) -> (bool, Option<String>)
```

**Catches:**
- `InvokeContractError::WasmInvocationFailed` → revert/trap
- `InvokeContractError::InvalidReturnType` → signature mismatch
- `InvokeContractError::InvalidArgument` → parameter mismatch
- Any `Err` from `try_invoke_contract` → environment error

**Returns:** `(success, error_message)` tuple (never panics)

---

## Acceptance Criteria Checklist

- [x] Failure-mode table in `docs/adr/ADR-003-settlement-flow.md` (each row tested)
- [x] No unbounded retry or silent swallow paths (all failures emitted)
- [x] Chaos test in `escrow/src/tests/chaos.rs` (settlement notifier failures interleaved with lifecycle)
- [x] Settlement finality guaranteed (bounded catch prevents revert)
- [x] Registry remains advisory (no changes; already correct)

---

## References

- **Detailed Implementation:** `SETTLEMENT_NOTIFICATION_REVERT_SEMANTICS_IMPLEMENTATION.md`
- **Architecture Decision:** `docs/adr/ADR-003-settlement-flow.md`
- **External Calls Wrapper:** `escrow/src/external_calls.rs`
- **Settlement Logic:** `escrow/src/settlement.rs`
- **Test Suite:** `escrow/src/tests/settlement_notifier_failures.rs`, `escrow/src/tests/chaos.rs`
