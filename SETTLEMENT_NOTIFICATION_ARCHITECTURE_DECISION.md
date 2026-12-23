# Settlement Notification Architecture: Failure Semantics

## Executive Summary

Settlement finality **must not depend** on external contract liveness. This document explains the architectural decision to use **bounded catch-and-record** for settlement notifier invocations, ensuring settlement always completes while maintaining operator visibility and recovery paths.

---

## Problem Statement

**Before (#1044):**
```rust
// DANGEROUS: Settlement reverts if notifier fails
env.invoke_contract::<()>(&notifier, &symbol_short!("on_settle"), args);
```

**Risk:** Notifier contract becomes unavailable → settlement transactions revert → escrow finality blocked.

---

## Solution: Bounded Catch-and-Record

### Design Principles

1. **Settlement Is Atomic:** Once funded and matured, escrow status becomes **2 (settled)** regardless of external call outcomes.
2. **Failures Are Visible:** Every failure is recorded in both storage and events for operator awareness.
3. **Recovery Is Explicit:** Operators invoke `retry_settlement_notification()` after fixing the external contract (never implicit auto-retry).
4. **Bounded Operations:** Single invocation per retry attempt; no loops or unbounded waits.

### Implementation Pattern

```rust
// Safe wrapper that never panics due to external call failures
let (success, error_msg) = notify_settlement_with_bounded_catch(
    env,
    notifier,
    invoice_id,
    funded_amount,
    yield_bps,
    settled_at,
);

if success {
    // Notifier accepted
    emit SettlementNotifierInvoked event
    clear SettlementNotificationPendingRetry flag
} else {
    // Notifier failed; settlement still completes
    emit SettlementNotificationFailed event
    set SettlementNotificationPendingRetry = true
    record error message in SettlementNotificationErrorMessage
}
// Settlement status = 2 in BOTH cases
```

---

## Architectural Layers

### Layer 1: External Call Wrapper

**Function:** `notify_settlement_with_bounded_catch`  
**Location:** `escrow/src/external_calls.rs`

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

**Behavior:**
- Uses `env.try_invoke_contract` (not `env.invoke_contract`)
- Catches all `InvokeContractError` variants
- Returns typed tuple (success flag, error message)
- **Never panics or reverts**

**Error Types Caught:**
```
InvokeContractError::WasmInvocationFailed      → "Notifier contract execution failed"
InvokeContractError::InvalidReturnType         → "Notifier returned non-unit type"
InvokeContractError::InvalidArgument           → "Invalid argument passed to notifier"
Err(_)                                         → "Unexpected error invoking notifier"
```

### Layer 2: Settlement Logic

**Function:** `notify_settlement_impl`  
**Location:** `escrow/src/settlement.rs`

**Responsibilities:**
1. Load escrow state (verify status=2 for settled)
2. Invoke bounded catch wrapper
3. Update storage based on result:
   - Success: clear retry flag, clear error message
   - Failure: set retry flag, record error message
4. Emit outcome event (always, regardless of result)

**Key Decision:** Settlement transitions to status=2 **before** invoking notifier (atomic).

### Layer 3: Operator-Driven Retry

**Function:** `retry_settlement_notification_impl`  
**Location:** `escrow/src/settlement.rs`

**Preconditions:**
- Escrow status must be 2 (settled)
- `SettlementNotificationPendingRetry` must be true
- Caller must be admin

**Flow:**
1. Verify preconditions (typed errors if not met)
2. Invoke notifier with bounded catch wrapper again
3. Update storage:
   - Success: clear retry flag, clear error message
   - Failure: keep retry flag set, update error message
4. Emit outcome event

**Public Entrypoint:**
```rust
pub fn retry_settlement_notification(env: Env) -> bool {
    Self::retry_settlement_notification_impl(env)
}
```

---

## State Machine

### Settlement Status Flow

```
Status 0 (Open) ──fund──> Status 1 (Funded) ──settle──> Status 2 (Settled) ──archive──> Status 5
                                                              ▲
                                                              │
                                    (Regardless of notifier outcome)
```

### Notification State Tracking

```
                              notify_settlement_impl()
                                    │
                        ┌───────────┴────────────┐
                        │                        │
                   Success                   Failure
                        │                        │
                 Emit SettlementNotifier   Emit SettlementNotification
                   Invoked event           Failed event
                        │                        │
                 retry_pending=false      retry_pending=true
                 error_msg cleared        error_msg recorded
                        │                        │
                        └───────────┬────────────┘
                                    │
                        (Operator calls retry_settlement_notification)
                                    │
                        ┌───────────┴────────────┐
                        │                        │
                   Success                   Failure
                        │                        │
                 retry_pending=false      retry_pending=still true
                 error_msg cleared        error_msg updated
                        │                        │
                        └───────────────────────┘
```

---

## Why This Design

### Rejected Alternative 1: Auto-Retry (Bad)
```rust
// NO: This can lead to retry storms and unbounded costs
while !notifier.call() {
    if retry_count++ > MAX_RETRIES { break; }
}
```

**Problems:**
- Unbounded transaction cost (loop iterations)
- Risk of retry storms under network stress
- No operator control
- Silent swallows if max retries exceeded

### Rejected Alternative 2: Fail Settlement (Bad)
```rust
// NO: This violates settlement finality
if !notifier.call() {
    return Err(SettlementFailed)
}
```

**Problems:**
- Notifier liveness becomes a dependency for settlement
- Escrow funding becomes hostage to external contract
- No recovery path for misconfigured notifier

### Selected: Bounded Catch-and-Record (Good)
```rust
// YES: Settlement completes; operator-driven recovery
let (success, error) = bounded_catch(...);
if !success {
    record_for_operator_retry(error);
}
```

**Advantages:**
- Settlement finality guaranteed
- Operator visibility and control
- Bounded operations (single call per retry)
- Clear recovery path
- Idempotent (safe to retry multiple times)

---

## Registry Pattern (Reference)

Registry integration **already implements this pattern** (unchanged):

```rust
pub(crate) fn register_with_registry_impl(env: Env) -> bool {
    let escrow = Self::load_escrow_require_admin(&env);
    let registry = Self::get_registry_ref_impl(env.clone());
    
    let successful = registry.as_ref().is_some_and(|registry| {
        crate::external_calls::register_escrow_with_registry(
            &env,
            registry,
            escrow.invoice_id.clone(),
            env.current_contract_address(),
        )
    });

    RegistryRegistrationAttempted { successful, ... }.publish(&env);
    successful
}
```

**Why it works:**
- Uses `try_invoke_contract` (bounded catch)
- Returns boolean (not panicking)
- Emits event documenting outcome
- Never blocks escrow operations

---

## Operational Guidance

### Monitoring Strategy

**Subscribe to these events:**

1. `SettlementNotifierInvoked` — Normal operation (no action)
2. `SettlementNotificationFailed` — Requires investigation
   - Check error message
   - Identify notifier issue
   - Fix and re-deploy notifier
   - Call `retry_settlement_notification()`

### Recovery Workflow

```
1. Settlement transaction succeeds (status=2)
   ✓ Escrow finality guaranteed
   
2. Operator observes SettlementNotificationFailed event
   ✓ Notifier is down / misconfigured
   
3. Operator fixes notifier contract
   ✓ Update notifier code, re-deploy, or point to backup
   
4. Operator calls retry_settlement_notification(invoice_id)
   ✓ Notifier should accept this time
   
5. If retry fails again:
   - Check operator logs and error message
   - Determine if notifier is permanently broken
   - If broken: operator may clear retry flag manually (future feature)
   - If transient: retry again after delay
```

### Error Message Catalog

| Message | Root Cause | Recovery |
|---------|-----------|----------|
| "Notifier contract execution failed (revert or trap)" | Notifier panicked | Fix notifier code; retry |
| "Notifier returned non-unit type (signature mismatch)" | Notifier `on_settle` has wrong return type | Fix notifier signature; retry |
| "Invalid argument passed to notifier" | Parameter count/types mismatch | Fix notifier interface; retry |
| "Unexpected error invoking notifier (environment error)" | Rare; Soroban host error | Investigate logs; retry |

---

## Testing Strategy

### Unit Tests
- ✅ Success path: `test_settlement_notifier_success`
- ✅ Revert caught: `test_settlement_notifier_revert_caught`
- ✅ Retry succeeds: `test_retry_settlement_notification_succeeds`
- ✅ Retry fails: `test_retry_settlement_notification_fails_again`

### Mock Contracts
- `SuccessNotifier` → returns unit type
- `FailingNotifier` → panics (revert)
- `MalformedReturnNotifier` → returns i128 (signature mismatch)

### Chaos Test
- `chaos_settlement_notifier_failures_interleaved_with_lifecycle` → 3 escrows with mixed outcomes all complete lifecycle

---

## Security Implications

### Threat Model

**Assumption:** Notifier contract is configured by governance/admin, so we trust its address but not its availability.

| Threat | Mitigation |
|--------|-----------|
| Notifier DOS attack | Settlement still completes; operator can retry after notifier is fixed |
| Notifier malicious revert | Caught and recorded; never blocks settlement |
| Notifier infinite loop | Soroban has gas limits; timeout during simulation; caught as failure |
| Notifier memory exhaustion | Soroban has memory limits; caught as failure |

### No New Attack Surface

- No new entrypoints expose internal state
- Retry entrypoint requires admin auth (same as other admin ops)
- Error messages are operational (not revealing secrets)
- Storage keys are deterministic (no new TOCTOU)

---

## Backward Compatibility

| Component | Change | Compat |
|-----------|--------|-------|
| Error codes | Added 216, 217 (new) | ✅ Append-only |
| Events | Added `SettlementNotificationFailed`, `SettlementNotificationRetried` | ✅ New events only |
| Storage | Added 2 new keys (optional, default to unset) | ✅ Existing reads unchanged |
| `notify_settlement` behavior | Now catches failures instead of panicking | ⚠️ Semantic change (intentional) |
| `settle` behavior | Unchanged (still returns settled escrow) | ✅ No change |
| Public APIs | Added `retry_settlement_notification` entrypoint | ✅ New API only |

**Breaking Change:** Clients expecting `notify_settlement` to panic on notifier failure will see different behavior (settlement proceeds). This is **intentional** per ADR-003.

---

## Performance Characteristics

| Operation | Gas Cost | Recurrence |
|-----------|----------|-----------|
| Bounded catch wrapper call | ~5-10K units (similar to normal invoke) | Once per settlement notification |
| Storage write (retry flag) | ~1-2K units | Once on failure; once on success |
| Event emission | ~1-2K units | Once per notification attempt |
| Operator-driven retry | Same as initial invocation | Operator-initiated (not automatic) |

**No loops, no unbounded costs.**

---

## Future Enhancements (Out of Scope)

1. **Auto-clear retry flag after timeout:** Operator can manually clear if notifier is permanently misconfigured
2. **Notifier contract library:** Reference implementation of `on_settle` callback
3. **Webhook integration:** Off-chain watcher that calls `retry_settlement_notification` after notifier fix detected
4. **Metrics dashboard:** Track settlement notification success rates

---

## References

- **ADR-003:** `docs/adr/ADR-003-settlement-flow.md` (Failure-Mode Table)
- **Implementation:** `escrow/src/external_calls.rs`, `escrow/src/settlement.rs`
- **Tests:** `escrow/src/tests/settlement_notifier_failures.rs`
- **Quick Reference:** `ISSUE_1044_CHANGES_QUICK_REFERENCE.md`

---

## Conclusion

This architecture guarantees **settlement finality** while maintaining **operator control** and **visibility** into external call outcomes. By using **bounded catch-and-record**, we avoid both the risks of auto-retry (unbounded costs) and hard-fail (liveness dependency), landing in a sweet spot of resilience and auditability.
