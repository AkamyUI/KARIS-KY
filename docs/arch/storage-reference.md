# Storage Reference

Detailed catalog of `DataKey` variants and contract types.

## Storage Layout Reference

| Key | Type | Storage | Indexed By | Description |
|-----|------|---------|------------|-------------|
| `Escrow` | bool/option | Instance | — | Full escrow snapshot ([`InvoiceEscrow`]); rewritten atomical... |
| `Version` | bool/option | Instance | — | Read with [`LiquifactEscrow::get_version`]. Never delete or ... |
| `VersionHistory` | bool/option | Instance | — | Read via [`LiquifactEscrow::get_version_history`].... |
| `InvestorContribution` | Address | Persistent | Address | **Persistent** storage. Absent ⇒ `0`. One entry per investor... |
| `LegalHold` | bool/option | Instance | — | Absent ⇒ `false` (no hold). Set through legacy admin activat... |
| `LegalHoldClearableAt` | bool/option | Instance | — | Absent ⇒ no clear request is pending.... |
| `LegalHoldClearDelay` | bool/option | Instance | — | [`LiquifactEscrow::set_legal_hold`]. Absent ⇒ `0`.... |
| `LegalHoldGuardian` | bool/option | Instance | — | Must be validated to differ from [`InvoiceEscrow::admin`] at... |
| `PendingLegalHoldProposal` | bool/option | Instance | — | Stores the reason string. Absent ⇒ no pending proposal.... |
| `SmeCollateralPledge` | bool/option | Instance | — | Absent when no commitment has been recorded. Replaceable by ... |
| `InvestorClaimed` | Address | Persistent | Address | **Persistent** storage. Absent ⇒ `false`. Written once; a se... |
| `FundingToken` | bool/option | Instance | — | Immutable after init.... |
| `Treasury` | bool/option | Instance | — | Immutable after init.... |
| `RegistryRef` | bool/option | Instance | — | Omitted from storage when unset at init. Absent ⇒ `None`.... |
| `YieldTierTable` | bool/option | Instance | — | **Trust:** values are protocol-supplied at deploy; the contr... |
| `FundingCloseSnapshot` | bool/option | Instance | — | Absent until the escrow reaches `status == 1`. See [`Funding... |
| `InvestorEffectiveYield` | Address | Persistent | Address | **Persistent** storage. Absent ⇒ falls back to [`InvoiceEscr... |
| `InvestorClaimNotBefore` | Address | Persistent | Address | **Persistent** storage. Absent ⇒ `0`. One entry per investor... |
| `InvestorFundingHistory` | Address | Persistent | Address | Absent ⇒ empty (investor has never funded). One entry per in... |
| `MinContributionFloor` | bool/option | Instance | — | Written as `0` even when unconfigured so reads always succee... |
| `MaxUniqueInvestorsCap` | bool/option | Instance | — | Absent ⇒ unlimited. Checked against [`DataKey::UniqueFunderC... |
| `MaxPerInvestorCap` | bool/option | Instance | — | Absent ⇒ unlimited. Checked against [`DataKey::InvestorContr... |
| `PendingAdmin` | bool/option | Instance | — | Absent ⇒ no pending handover. Cleared after successful accep... |
| `UniqueFunderCount` | bool/option | Instance | — | Written as `0` at init; incremented once per new investor in... |
| `PrimaryAttestationHash` | bool/option | Instance | — | Absent until [`LiquifactEscrow::bind_primary_attestation_has... |
| `AttestationAppendLog` | bool/option | Instance | — | Absent ⇒ empty log. See [`LiquifactEscrow::append_attestatio... |
| `AttestationRevoked` | u32 | Instance | u32 | Preserves the original digest for auditability while signall... |
| `AllowlistActive` | bool/option | Instance | — | When true, only allowlisted addresses may call [`LiquifactEs... |
| `InvestorAllowlisted` | Address | Persistent | Address | Whether a specific address is permitted to fund when [`DataK... |
| `InvestorRefunded` | Address | Instance | Address | Absent ⇒ `false`. Written once; prevents double-refund.... |
| `DistributedPrincipal` | bool/option | Instance | — | `outstanding = funded_amount - distributed_principal`.... |
| `FundingDeadline` | bool/option | Instance | — | Optional funding deadline (ledger timestamp); after it passe... |
| `DisputePaused` | bool/option | Instance | — | Absent ⇒ no dispute pause active.... |
| `SettledAmount` | bool/option | Instance | — | the escrow is fully settled. Absent ⇒ 0 (no partial settleme... |
| `InvestorReinvestElection` | Address | Persistent | Address | **Persistent** storage. Absent ⇒ `false` (no reinvestment). ... |
| `InvestorReinvestTarget` | Address | Persistent | Address | Used with [`DataKey::InvestorReinvestElection`].... |
| `InvestorReinvestedAmount` | Address | Persistent | Address | Tracking separate from [`DataKey::InvestorContribution`] to ... |
| `ReinvestmentAuditLog` | bool/option | Instance | — | Absent ⇒ empty log.... |
| `YieldDistributionShare` | Address | Persistent | Address | Written by [`LiquifactEscrow::settle`] when auto-distributio... |
| `YieldAutoDistributionEnabled` | bool/option | Instance | — | Absent ⇒ false (default off, backwards-compatible). Set duri... |
| `MigrationExecutionLog` | u32, u32 | Instance | u32, u32 | with the same version pair fails with [`EscrowError::Migrati... |
| `MigrationCompletedAt` | u32, u32 | Instance | u32, u32 | Absent ⇒ no migration record. Companion to [`DataKey::Migrat... |

## Storage Access Cost Map

The ignored Soroban budget benchmark measures direct reads and writes for each
representative storage shape. Run
`cargo test -p karis_ky_escrow storage_key_access_costs -- --ignored --nocapture`
to print the stable CSV format and current CPU-instruction/memory-byte costs.
Values are intentionally not estimated: benchmark output is environment/toolchain
specific, and the checked-in source tree must be run to record a measurement.

| Storage shape | Representative key/value | Tier | Read CPU / memory | Write CPU / memory | Cost output class |
|---|---|---|---|---|---|
| Scalar instance | `LegalHold` / `bool` | Instance | Not measured here | Not measured here | `scalar_instance` |
| Per-investor vector | `InvestorFundingHistory(Address)` / `Vec<InvestorFundingRecord>` | Persistent | Not measured here | Not measured here | `investor_vec_persistent` |
| Bucket aggregate | Test-only `InvestorContributionBucket(u32)` / `i128` | Instance | Not measured here | Not measured here | `bucket_aggregate_fixture` |
| Snapshot blob | `Escrow` / `InvoiceEscrow` | Instance | Not measured here | Not measured here | `escrow_snapshot_blob` |

The bucket row is a serialization-shaped fixture only: the active `DataKey`
definition does not currently declare `InvestorContributionBucket`, although
contract code references it. The summary frequency map likewise describes
referenced summary keys, some of which are absent from the enum. No storage-layout
change is made by this benchmark.

### `get_escrow_summary` access frequency

Counts below are per entrypoint call, derived from its getter call graph.

| Key | Reads per call | Summary field/use |
|---|---:|---|
| `Escrow` | 2 | State and maturity-lock flag |
| `LegalHold` | 1 | Legal-hold status |
| `LegalHoldReason` | 1 | Legal-hold reason |
| `FundingCloseSnapshot` | 1 | Funding-close snapshot |
| `UniqueFunderCount` | 1 | Funder count |
| `AllowlistActive` | 1 | Allowlist status |
| `DisputePaused` | 1 | Dispute-pause status/expiry |
| `Version` | 1 | Schema version |
| `SmeCollateralPledge` | 1 | Collateral metadata |
| `PrimaryAttestationHash` | 1 | Attestation-presence flag |
| `AttestationAppendLog` | 1 | Attestation log length |
| `YieldToken` | 1 | Yield-token address |
| `OracleContract` | 1 | Oracle address |
| `NftContract` | 1 | NFT address |
| `SettlementNft` | 1 | Settlement NFT metadata |

### Additional hot-entrypoint access counts

`settle` counts are from `settle_gas_benchmark.rs`; read/write values are
per call and conditional accesses are noted.

| Entrypoint | Key | Reads | Writes |
|---|---|---:|---:|
| `settle` | `Escrow` | 1 | 1 |
| `settle` | `SettledAmount` | 1 | 1 |
| `settle` | `FundingCloseSnapshot` | 1 | 0 |
| `settle` | `FeePercentage` | 1 | 0 |
| `settle` | `YieldAutoDistributionEnabled` | 1 | 0 |

The duplicated `Escrow` read is the first optimization follow-up candidate;
the corresponding issue should retain before/after budget output when the
benchmark is run with the project toolchain.

## DataKey Storage-Placement Audit

Audit of every `DataKey` variant defined in `escrow/src/lib.rs`, classifying its
storage tier and estimating its approximate serialized size. Sizes are rough
upper bounds for the Soroban XDR encoding of the value (excluding the key
itself); `Address` values are ~40–56 bytes, `i128`/`u64` are 16/8 bytes, and
`bool`/`u32` are 1/4 bytes. This audit is informational only — **no storage
migration is performed in this issue**.

| Key | Storage | Approx. size | Read frequency | Recommendation |
|-----|---------|--------------|----------------|----------------|
| `Escrow` | Instance | ~200–300 B | Every call | Keep in instance; single hot snapshot. |
| `Version` | Instance | ~4 B | Rare | Keep in instance; tiny. |
| `InvestorContribution` | Persistent | ~56 B | Per investor | Already persistent. |
| `LegalHold` | Instance | ~1 B | Frequent | Keep in instance. |
| `LegalHoldClearableAt` | Instance | ~8 B | Rare | Keep in instance; tiny. |
| `LegalHoldClearDelay` | Instance | ~8 B | Rare | Keep in instance; tiny. |
| `SmeCollateralPledge` | Instance | ~80 B | Rare | Keep in instance; small. |
| `InvestorClaimed` | Persistent | ~56 B | Per investor | Already persistent. |
| `FundingToken` | Instance | ~56 B | Frequent | Keep in instance. |
| `Treasury` | Instance | ~56 B | Frequent | Keep in instance. |
| `RegistryRef` | Instance | ~56 B | Rare | Keep in instance; small. |
| `YieldTierTable` | Instance | ~100–400 B | Frequent | Keep in instance; bounded table. |
| `FundingCloseSnapshot` | Instance | ~40 B | Frequent | Keep in instance. |
| `InvestorEffectiveYield` | Persistent | ~56 B | Per investor | Already persistent. |
| `InvestorClaimNotBefore` | Persistent | ~56 B | Per investor | Already persistent. |
| `MinContributionFloor` | Instance | ~16 B | Frequent | Keep in instance. |
| `MaxUniqueInvestorsCap` | Instance | ~4 B | Frequent | Keep in instance. |
| `MaxPerInvestorCap` | Instance | ~16 B | Frequent | Keep in instance. |
| `PendingAdmin` | Instance | ~56 B | Rare | Keep in instance; small. |
| `UniqueFunderCount` | Instance | ~4 B | Frequent | Keep in instance. |
| `PrimaryAttestationHash` | Instance | ~32 B | Frequent | Keep in instance; single digest. |
| `AttestationAppendLog` | Instance | **Unbounded** (grows per append) | Rare | **Move to persistent.** Grows without bound; loading it on every call inflates instance cost. |
| `AttestationLogEntry` | Instance | ~64–96 B per entry | Rare | **Move to persistent.** Only read when auditing the log. |
| `AttestationTimestamp` | Instance | ~8 B per entry | Rare | **Move to persistent.** Append-only audit metadata. |
| `AttestationTag` | Instance | ~32 B per entry | Rare | **Move to persistent.** Append-only audit metadata. |
| `AttestationRevoked` | Instance | ~4 B per entry | Rare | **Move to persistent.** Revocation flags are audit-only. |
| `VersionHistory` | Instance | **Unbounded** (grows per upgrade) | Rare | **Move to persistent.** History grows monotonically; not needed on hot paths. |
| `InvestorFundingHistory` | Persistent | Bounded vector | Per investor | Already persistent; scales with investor count. |
| `AllowlistActive` | Instance | ~1 B | Frequent | Keep in instance. |
| `InvestorAllowlisted` | Persistent | ~56 B | Per investor | Already persistent. |
| `InvestorRefunded` | Instance | ~56 B | Per investor | Monitor if the investor count grows large. |
| `DistributedPrincipal` | Instance | ~16 B | Frequent | Keep in instance. |
| `FundingDeadline` | Instance | ~8 B | Frequent | Keep in instance. |
| `YieldSlippageThreshold` | Instance | ~16 B | Frequent | Keep in instance. |

### Recommendations

1. **Attestation append log family** (`AttestationAppendLog`,
   `AttestationLogEntry`, `AttestationTimestamp`, `AttestationTag`,
   `AttestationRevoked`): evaluate persistent storage before increasing log
   limits; no migration is proposed here.
2. **`VersionHistory`**: evaluate persistent storage if the history becomes
   large; it is primarily used for migration/diagnostics.
3. **`InvestorFundingHistory`**: already uses persistent storage and is bounded
   per investor.
4. **`InvestorAllowlisted`**: already uses persistent storage.
5. No storage-layout changes are made by this benchmark task.


## Contract Types

### InvoiceEscrow (State Root)
| Field | Type | Purpose |
|-------|------|---------|
| `invoice_id` | `Symbol` | State tracking |
| `admin` | `Address` | State tracking |
| `sme_address` | `Address` | State tracking |
| `amount` | `i128` | State tracking |
| `funding_target` | `i128` | State tracking |
| `funded_amount` | `i128` | State tracking |
| `yield_bps` | `i64` | State tracking |
| `maturity` | `u32` | State tracking |
| `status` | `u32` | State tracking |
| `guardian` | `Option<Address>` | State tracking |


### ContractLimits
| Field | Type |
|-------|------|
| `max_attestation_append_entries` | `u32` |
| `max_reinvestment_audit_entries` | `u32` |
| `max_investor_history_entries` | `u32` |
| `max_admin_roles` | `u32` |
| `max_multisig_signers` | `u32` |
| `max_multisig_operations` | `u32` |
| `max_investor_allowlist_batch` | `u32` |
| `max_fund_batch` | `u32` |
| `max_batch_claim` | `u32` |
| `investor_bucket_count` | `u32` |
| `max_dust_sweep_amount` | `i128` |
| `max_dispute_pause_duration_secs` | `u64` |
| `max_invoice_id_string_len` | `u32` |
| `instance_ttl_min_extension_ledgers` | `u32` |
| `persistent_ttl_min_extension_ledgers` | `u32` |
| `max_ttl_bump_batch` | `u32` |
| `max_snapshot_name_len` | `u32` |
| `max_state_snapshots` | `u32` |
| `legal_hold_proposal_ttl_secs` | `u64` |

### TraceEvent
| Field | Type |
|-------|------|
| `level` | `u32` |
| `operation` | `Symbol` |
| `key_name` | `Symbol` |
| `timestamp` | `u64` |
| `message` | `String` |

### ReinvestmentAuditEntry
| Field | Type |
|-------|------|
| `investor` | `Address` |
| `invoice_id` | `Symbol` |
| `target_escrow` | `Option<Address>` |
| `reinvested_amount` | `i128` |
| `elected_at_ledger_timestamp` | `u64` |
| `elected_at_ledger_sequence` | `u32` |

### InvestorFundingRecord
| Field | Type |
|-------|------|
| `checkpoint` | `Symbol` |
| `timestamp` | `u64` |
| `amount` | `i128` |
| `cumulative_total` | `i128` |

### MultisigPolicy
| Field | Type |
|-------|------|
| `operations` | `Vec<Symbol>` |
| `signers` | `Vec<Address>` |
| `threshold` | `u32` |

### UpgradeCompatibilityReport
| Field | Type |
|-------|------|
| `compatible` | `bool` |
| `reason` | `String` |
| `current_schema` | `u32` |

### ErrorDiagnostic
| Field | Type |
|-------|------|
| `error_code` | `u32` |
| `message` | `String` |
| `recovery_action` | `String` |
| `context` | `Option<String>` |

### EscrowSnapshot
| Field | Type |
|-------|------|
| `escrow` | `InvoiceEscrow` |
| `schema_version` | `u32` |
| `legal_hold` | `bool` |
| `funding_close_snapshot` | `EscrowCloseSnapshot` |
| `unique_funder_count` | `u32` |
| `is_allowlist_active` | `bool` |
| `sme_collateral_commitment` | `CollateralCommitmentSnapshot` |
| `primary_attestation_hash` | `Option<BytesN<32>>` |
| `attestation_log_length` | `u32` |
| `sanctions_provider` | `Option<Address>` |
| `funding_token` | `Address` |
| `treasury` | `Address` |
| `registry` | `Option<Address>` |
| `version_history` | `Vec<(u32` |

### BuildMetadata
| Field | Type |
|-------|------|
| `schema_version` | `u32` |
| `interface_version` | `u32` |
| `git_commit` | `String` |
| `git_full_commit` | `String` |
| `build_timestamp` | `String` |
| `pkg_version` | `String` |
| `rust_version` | `String` |

### EscrowHealthMetrics
| Field | Type |
|-------|------|
| `funding_progress_percent` | `u32` |
| `days_to_maturity` | `i64` |
| `unique_investor_count` | `u32` |
| `average_contribution_size` | `i128` |
| `estimated_yield_payout` | `i128` |

### InvestorCapStatus
| Field | Type |
|-------|------|
| `max` | `u32` |
| `current` | `u32` |
| `remaining` | `u32` |
| `is_full` | `bool` |

### RegistryListing
| Field | Type |
|-------|------|
| `escrow_address` | `Address` |
| `invoice_id` | `Symbol` |
| `sme_address` | `Address` |
| `created_at` | `u64` |
| `status` | `u32` |
| `funding_target` | `i128` |

### AuditLogFilter
| Field | Type |
|-------|------|
| `after_timestamp` | `Option<u64>` |
| `tag_prefix` | `Option<Symbol>` |

### AttestationLogEntry
| Field | Type |
|-------|------|
| `digest` | `BytesN<32>` |
| `index` | `u32` |
| `timestamp` | `u64` |
| `tag` | `Symbol` |
| `revoked` | `bool` |

### AuditLogPage
| Field | Type |
|-------|------|
| `entries` | `Vec<AttestationLogEntry>` |
| `total_count` | `u32` |

### StateInconsistencyReport
| Field | Type |
|-------|------|
| `funded_exceeds_target_stale` | `bool` |
| `funded_positive_status_open` | `bool` |
| `funded_zero_status_advanced` | `bool` |
| `funders_exist_status_open` | `bool` |
| `no_funders_advanced_status` | `bool` |
| `snapshot_exists_not_funded` | `bool` |
| `snapshot_missing_post_funded` | `bool` |
| `settled_before_maturity_lock` | `bool` |
| `invalid_funding_amounts` | `bool` |
| `invalid_status_value` | `bool` |

### ComplianceReport
| Field | Type |
|-------|------|
| `legal_hold_active` | `bool` |
| `is_allowlist_active` | `bool` |
| `kyc_provider` | `Option<Address>` |
| `sanctions_provider` | `Option<Address>` |
| `unique_investor_count` | `u32` |
| `generated_at_ledger_timestamp` | `u64` |

### SmeCollateralCommitment
| Field | Type |
|-------|------|
| `asset` | `Symbol` |
| `amount` | `i128` |
| `recorded_at` | `u32` |

### SnapshotDelta
| Field | Type |
|-------|------|
| `delta_id` | `u32` |
| `recorded_at` | `u32` |
| `based_on_delta_id` | `u32` |
| `funded_amount_delta` | `i128` |
| `maturity` | `u32` |
| `status` | `u32` |
| `admin` | `Option<Address>` |
| `sme_address` | `Option<Address>` |

### YieldTier
| Field | Type |
|-------|------|
| `min_lock_secs` | `u32` |
| `yield_bps` | `i64` |

### FundingCloseSnapshot
| Field | Type |
|-------|------|
| `total_principal` | `i128` |
| `funding_target` | `i128` |
| `closed_at_ledger_timestamp` | `u32` |
| `closed_at_ledger_sequence` | `u32` |

### TokenMetadataCache
| Field | Type |
|-------|------|
| `decimals` | `u32` |
| `cached_at_ledger_timestamp` | `u32` |
| `cached_at_ledger_sequence` | `u32` |

### EscrowSummary
| Field | Type |
|-------|------|
| `escrow` | `InvoiceEscrow` |
| `has_maturity_lock` | `bool` |
| `legal_hold` | `bool` |
| `funding_close_snapshot` | `EscrowCloseSnapshot` |
| `unique_funder_count` | `u32` |
| `is_allowlist_active` | `bool` |
| `schema_version` | `u32` |
| `sme_collateral_commitment` | `CollateralCommitmentSnapshot` |
| `has_primary_attestation` | `bool` |
| `attestation_log_length` | `u32` |
| `yield_token` | `Option<Address>` |
| `oracle_contract` | `Option<Address>` |
| `nft_contract` | `Option<Address>` |
| `settlement_nft` | `Option<SettlementNftMetadata>` |

### YieldDistributionSnapshot
| Field | Type |
|-------|------|
| `payout_amount` | `i128` |
| `captured_at_ledger_timestamp` | `u64` |
| `captured_at_ledger_sequence` | `u32` |

### SettlementNftMetadata
| Field | Type |
|-------|------|
| `token_id` | `u32` |
| `minted_at_ledger_timestamp` | `u64` |

### DisputePauseState
| Field | Type |
|-------|------|
| `ticket_id` | `String` |
| `paused_at_ledger_timestamp` | `u32` |
| `expires_at_ledger_timestamp` | `u32` |


## Contract Entrypoints

| Entrypoint | Auth Required | Purpose |
|------------|---------------|---------|
| `get_funding_token()` | — | Returns the SEP-41 funding token bound at [`Liquif... |
| `get_treasury()` | TREASURY | /// **Immutable:** set once at init; cannot change... |
| `get_registry_ref()` | — | No on-chain logic in this contract consults it. Ca... |
| `register_with_registry()` | ADMIN | Best-effort registration with the immutable regist... |
| `get_token_metadata_cache()` | — | calls during fund operations. Returns [`None`] if ... |
| `get_pending_admin()` | ADMIN | Returns the optional pending admin address waiting... |
| `verify_asset_custody()` | ADMIN | negative values indicate a shortfall. /// # Author... |
| `has_maturity_lock()` | SME | `Env::ledger().timestamp() >= maturity`. `false` m... |
| `sweep_terminal_dust()` | — | /// # Errors Emits typed [`EscrowError`] codes for... |
| `archive_escrow()` | INVESTOR | Emits [`EscrowError::EscrowAlreadyArchived`] if al... |
| `get_escrow()` | — | ... |
| `get_funding_stats()` | — | Returns funding statistics including unique funder... |
| `rotate_beneficiary()` | SME | |-----------|-------------| | Legal hold active | ... |
| `get_version()` | — | ... |
| `get_interface_version()` | — | arguments or return values. /// See `docs/escrow-i... |
| `get_build_metadata()` | — | /// The `schema_version` and `interface_version` r... |
| `get_limits()` | — | are compile-time constants, not on-chain storage. ... |
| `get_funding_deadline()` | — | Get the optional funding deadline (ledger timestam... |
| `is_funding_expired()` | — | Get the optional funding deadline (ledger timestam... |
| `check_escrow_health()` | — | - `funded_ratio_bps`: basis points ratio (0–10_000... |
| `get_legal_hold()` | — | Whether a compliance/legal hold is active (default... |
| `get_legal_hold_status()` | — | Whether a compliance/legal hold is active (default... |
| `get_legal_hold_reason()` | — | Returns the reason for the current legal hold, if ... |
| `get_legal_hold_clear_delay()` | — | Configured minimum delay between [`LiquifactEscrow... |
| `get_legal_hold_clearable_at()` | — | Reserved minimum ledger timestamp at which a pendi... |
| `get_min_contribution_floor()` | INVESTOR | /// **Ceilings:** [`InvoiceEscrow::funding_target`... |
| `get_max_unique_investors_cap()` | ADMIN | Optional cap on **distinct** investor addresses (`... |
| `get_max_per_investor_cap()` | INVESTOR | Optional cap on total principal for a single inves... |
| `get_yield_tier_table()` | INVESTOR | Absent ⇒ unlimited. Enforced on every deposit. The... |
| `get_unique_funder_count()` | — | Distinct funders counted so far (each address coun... |
| `get_escrow_health_metrics()` | INVESTOR | has passed (i.e., settlement is already possible).... |
| `get_escrow_summary()` | — | Bundles multiple read-only values to return a comp... |
| `get_registry_listing()` | — | on-chain source for registry listings. /// # Retur... |
| `get_investor_cap_status()` | — | `max` is set to `u32::MAX` and `is_full` is always... |
| `bind_primary_attestation_hash()` | — | /// # Errors - [`EscrowError::AttestationHashAlrea... |
| `get_primary_attestation_hash()` | — | ... |
| `append_attestation_digest()` | — | [`LiquifactEscrow::query_attestation_logs`]; pass ... |
| `get_attestation_append_log()` | — | ... |
| `get_yield_claim_delegate()` | INVESTOR | Public API: Check the current delegate for an inve... |
| `is_yield_claim_delegate_revoked()` | INVESTOR | Public API: Check whether an investor's delegation... |
| `get_contribution()` | INVESTOR | Public API: contribution recorded for `investor` (... |
| `get_investor_history()` | INVESTOR | or `"funding_close"` for the deposit that closes f... |
| `get_investor_history_page()` | INVESTOR | returned if `investor` never funded or `offset >= ... |
| `get_funding_close_snapshot()` | — | /// The snapshot is write-once. It records the ful... |
| `get_funding_close_merkle_root()` | INVESTOR | pairs at the moment the escrow became funded. Off-... |
| `get_investor_yield_bps()` | INVESTOR | calls add principal at this rate. Defaults to [`In... |
| `get_investor_claim_not_before()` | INVESTOR | Earliest ledger timestamp for [`LiquifactEscrow::c... |
| `get_yield_slippage_threshold()` | INVESTOR | Returns `0` if slippage detection is disabled (no ... |
| `get_fee_percentage()` | TREASURY | Returns the configured protocol fee percentage in ... |
| `get_max_funding_rate()` | TREASURY | the fee is transferred to treasury. Returns the co... |
| `is_funding_paused()` | ADMIN | Returns `true` when funding is paused (auto-paused... |
| `get_investor_yield_slippage()` | INVESTOR | - `actual_yield_bps`: investor's effective yield (... |
| `get_sme_collateral_commitment()` | SME | Retrieve the currently recorded SME collateral com... |
| `detect_state_inconsistencies()` | — | /// # Authorization /// None — pure read; no auth ... |
| `revoke_attestation_digest()` | — | ... |
| `is_attestation_revoked()` | — | ... |
| `is_investor_claimed()` | — | ... |
| `get_investor_lock_in_until()` | INVESTOR | Returns the ledger timestamp until which this inve... |
| `record_sme_collateral_commitment()` | SME | - [`EscrowError::CollateralUpdateAfterSettlement`]... |
| `set_legal_hold()` | ADMIN | **Governance posture:** production `admin` must be... |
| `propose_legal_hold()` | — | Propose a legal hold for guardian confirmation. Pr... |
| `confirm_legal_hold()` | — | Confirm a pending legal hold using the configured ... |
| `set_escrow_paused()` | ADMIN | `lower_max_unique_investors` / `update_funding_tar... |
| `is_escrow_paused()` | — | Read the current paused state. /// `true` when the... |
| `request_clear_legal_hold()` | — | returned ledger timestamp is reached. /// # Errors... |
| `enable_yield_auto_distribution()` | ADMIN | /// # Returns /// The updated [`TokenMetadataCache... |
| `disable_yield_auto_distribution()` | ADMIN | Has no effect on already-claimed investors (claim ... |
| `is_yield_auto_dist_enabled()` | INVESTOR | /// When enabled, [`LiquifactEscrow::settle`] pre-... |
| `revalidate_token_cache()` | ADMIN | /// # Returns /// The updated [`TokenMetadataCache... |
| `set_allowlist_active()` | INVESTOR | Enable or disable the investor allowlist. When ena... |
| `is_allowlist_active()` | — | ... |
| `resume_funding()` | ADMIN | Clears the [`DataKey::FundingPaused`] flag. Does n... |
| `set_max_funding_rate()` | ADMIN | Adjust the per-ledger maximum funding rate. /// Us... |
| `set_investor_allowlisted()` | INVESTOR | Add or remove an investor from the allowlist.... |
| `set_investors_allowlisted()` | INVESTOR | `set_investor_allowlisted` individually for each e... |
| `is_investor_allowlisted()` | — | ... |
| `clear_legal_hold()` | — | Convenience alias for [`LiquifactEscrow::set_legal... |
| `propose_legal_hold()` | — | /// # Errors /// | Condition | Typed error | |----... |
| `confirm_legal_hold()` | — | | Condition | Typed error | |-----------|---------... |
| `update_funding_target()` | — | ... |
| `lower_max_unique_investors()` | INVESTOR | /// # Panics - If the escrow is not open. - If no ... |
| `migrate()` | — | /// See `docs/OPERATOR_RUNBOOK.md` §2 for step-by-... |
| `query_attestation_logs()` | — | - `offset`: Number of matching entries to skip bef... |
| `export_escrow_snapshot()` | INVESTOR | /// The snapshot **does not** include per-investor... |
| `get_version_history()` | — | [`LiquifactEscrow::init`] and on each successful [... |
| `upgrade()` | — | new WASM would corrupt stored data. Operators must... |
| `fund()` | — | /// # Errors Emits typed [`EscrowError`] codes for... |
| `fund_with_commitment()` | INVESTOR | from the same investor must use [`LiquifactEscrow:... |
| `partial_settle()` | ADMIN | Closes funding early for an under-funded invoice, ... |
| `notify_settlement()` | INVESTOR | /// # Errors Emits [`EscrowError::SettlementNotifi... |
| `settle()` | — | ... |
| `clone_settled_escrow()` | ADMIN | - [`EscrowError::InvoiceIdInvalidCharset`] — `new_... |
| `withdraw()` | — | 7. Event emission. /// # Errors - [`EscrowError::L... |
| `claim_investor_payout()` | INVESTOR | 6. Idempotent early-return on `InvestorClaimed`. 7... |
| `batch_claim_investor_payouts()` | INVESTOR | in their commitment lock period are silently skipp... |
| `claim_payout_as_delegate()` | INVESTOR | - [`EscrowError::DelegationRevoked`] if the delega... |
| `set_yield_claim_delegate()` | INVESTOR | - Overwrites any previous delegation. /// # Valida... |
| `revoke_yield_claim_delegate()` | INVESTOR | - After revocation, only the investor can call [`L... |
| `reinvest_yield()` | INVESTOR | - [`EscrowError::ReinvestTargetEscrowNotFunding`] ... |
| `compute_investor_payout()` | — | All multiplications use [`i128::checked_mul`] and ... |
| `verify_investor_proof()` | — | or the proof does not validate. /// # Security ///... |
| `update_maturity()` | — | ... |
| `bump_ttl()` | INVESTOR | persistent keys, in a single call. /// # Bounds //... |
| `propose_admin()` | ADMIN | /// Requires current admin authorization. The dest... |
| `accept_admin()` | ADMIN | /// The address stored in [`DataKey::PendingAdmin`... |
| `transfer_admin()` | ADMIN | This function now only proposes `new_admin` by del... |
| `cancel_funding()` | INVESTOR | After cancellation, investors may recover their pr... |
| `refund()` | INVESTOR | /// # Errors Emits typed [`EscrowError`] codes whe... |
| `is_investor_refunded()` | INVESTOR | Whether an investor has already received a refund ... |
| `get_distributed_principal()` | INVESTOR | Total principal already returned to investors via ... |
| `pause_dispute()` | — | - [`EscrowError::DisputePauseDurationNotPositive`]... |
| `resume_dispute()` | ADMIN | # Guard ordering /// 1. Dispute pause existence ch... |
| `get_dispute_pause()` | — | Get the current dispute pause state, if active. //... |
| `is_dispute_pause_active()` | — | Check whether a dispute pause is currently active.... |
| `get_investor_position()` | — | separate calls: contributed principal, effective y... |