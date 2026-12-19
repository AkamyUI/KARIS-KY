# Escrow `missing_docs` exemptions

`escrow/src/lib.rs` enables `missing_docs` crate-wide. These existing contract-event structs are
the only explicit exemptions; their Soroban event names and payload schemas are retained as
compatibility-sensitive ABI records, and documenting every legacy payload field is deferred.
New event types and other public items must be documented or added here with a deliberate
`#[allow(missing_docs)]`.

| Exempt event type |
| --- |
| `SmeWithdrew` |
| `InvestorPayoutClaimed` |
| `BatchInvestorPayoutsClaimed` |
| `YieldDistSnapshotCreated` |
| `AutoDistributedYieldClaimed` |
| `YieldAutoDistributionEnabled` |
| `YieldAutoDistributionDisabled` |
| `TokenCacheRevalidated` |
| `SettlementNotifierInvoked` |
| `FundingCloseMerkleRootBound` |
| `StateInconsistenciesDetected` |
| `YieldSlippageWarning` |
| `FundingCancelled` |
| `InvestorRefundedEvt` |
| `TreasuryDustSwept` |
| `AssetCustodyVerified` |
| `PrimaryAttestationBound` |
| `AttestationBoundEvt` |
| `AttestationDigestAppended` |
| `AttestationDigestRevoked` |
| `AllowlistEnabledChanged` |
| `InvestorAllowlistChanged` |
| `ComplianceReportGenerated` |
| `ProtocolFeeCollected` |
| `YieldReinvestmentElected` |
| `YieldReinvested` |
| `FundingPausedEvent` |
| `FundingResumedEvent` |
| `YieldTokenBound` |
| `YieldUnwrapped` |
| `OracleSettlementVerified` |
| `SettlementNftMinted` |
| `ErrorDiagnosticEmitted` |
| `EscrowHealthWarning` |
| `YieldClaimDelegationSet` |
| `YieldClaimDelegationRevoked` |
| `ContractUpgraded` |
| `EscrowCloned` |
