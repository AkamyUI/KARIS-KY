use super::{assert_contract_error, default_init, deploy, install_stellar_asset_token, setup};
use crate::{DataKey, EscrowError, InvoiceEscrow};
use soroban_sdk::{symbol_short, testutils::Address as _, vec, Address, Env, String};

const MATRIX: &str = include_str!("../../../docs/arch/state-machine.csv");
const STATUSES: [u32; 6] = [0, 1, 2, 3, 4, 5];
const ACTIONS: [&str; 27] = [
    "fund",
    "fund_with_commitment",
    "batch_fund",
    "fund_batch",
    "update_funding_target",
    "lower_max_unique_investors",
    "update_maturity",
    "cancel_funding",
    "partial_settle",
    "settle",
    "withdraw",
    "claim_investor_payout",
    "claim_payout_as_delegate",
    "batch_claim_investor_payouts",
    "notify_settlement",
    "refund",
    "archive_escrow",
    "clone_settled_escrow",
    "sweep_terminal_dust",
    "reinvest_yield",
    "reinvest_target_status",
    "rotate_beneficiary",
    "record_sme_collateral_commitment",
    "update_sme_collateral_commitment",
    "set_legal_hold",
    "propose_legal_hold",
    "confirm_legal_hold",
];

fn status_gated_public_methods(source: &str) -> Vec<std::string::String> {
    let bytes = source.as_bytes();
    let mut methods: Vec<std::string::String> = Vec::new();

    for (start, _) in source.match_indices("pub fn ") {
        let line_start = source[..start]
            .rfind('\n')
            .map(|offset| offset + 1)
            .unwrap_or(0);
        if !source[line_start..start].trim().is_empty() {
            continue;
        }

        let name_start = start + "pub fn ".len();
        let name_end = source[name_start..]
            .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .map(|offset| name_start + offset)
            .unwrap_or(source.len());
        let name = &source[name_start..name_end];
        let Some(open_offset) = source[name_end..].find('{') else {
            continue;
        };
        let open = name_end + open_offset;

        let mut depth = 0usize;
        let mut cursor = open;
        let mut in_string = false;
        let mut escaped = false;
        let mut block_comment_depth = 0usize;
        let mut in_line_comment = false;

        while cursor < bytes.len() {
            let current = bytes[cursor];
            let next = bytes.get(cursor + 1).copied();

            if in_line_comment {
                if current == b'\n' {
                    in_line_comment = false;
                }
            } else if block_comment_depth > 0 {
                if current == b'/' && next == Some(b'*') {
                    block_comment_depth += 1;
                    cursor += 1;
                } else if current == b'*' && next == Some(b'/') {
                    block_comment_depth -= 1;
                    cursor += 1;
                }
            } else if in_string {
                if escaped {
                    escaped = false;
                } else if current == b'\\' {
                    escaped = true;
                } else if current == b'"' {
                    in_string = false;
                }
            } else if current == b'/' && next == Some(b'/') {
                in_line_comment = true;
                cursor += 1;
            } else if current == b'/' && next == Some(b'*') {
                block_comment_depth = 1;
                cursor += 1;
            } else if current == b'"' {
                in_string = true;
            } else if current == b'{' {
                depth += 1;
            } else if current == b'}' {
                depth -= 1;
                if depth == 0 {
                    let body = &source[open..=cursor];
                    if body.contains(".status")
                        && ["==", "!=", ">=", "<=", ">", "<"]
                            .iter()
                            .any(|operator| body.contains(operator))
                        && body.contains("EscrowError::")
                    {
                        methods.push(name.to_string());
                    }
                    break;
                }
            }
            cursor += 1;
        }
    }

    methods
}

#[test]
#[allow(deprecated)]
fn documented_status_action_matrix_is_exhaustive_and_typed() {
    assert_eq!(
        MATRIX.lines().next(),
        Some("status,status_name,action,result,error_code,error_name,notes")
    );
    let rows: Vec<Vec<&str>> = MATRIX
        .lines()
        .skip(1)
        .map(|line| line.split(',').collect())
        .collect();
    assert_eq!(rows.len(), STATUSES.len() * ACTIONS.len());
    assert!(rows.iter().all(|row| row.len() == 7));

    for status in STATUSES {
        for action in ACTIONS {
            let matching: Vec<_> = rows
                .iter()
                .filter(|row| row[0].parse::<u32>().unwrap() == status && row[2] == action)
                .collect();
            assert_eq!(
                matching.len(),
                1,
                "missing or duplicate row: {status}/{action}"
            );

            let row = matching[0];
            if row[3] == "allowed" {
                assert!(row[4].is_empty() && row[5].is_empty());
                continue;
            }

            assert_eq!(row[3], "error", "unknown result in row {row:?}");
            let expected = match action {
                "fund" => EscrowError::EscrowNotOpenForFunding,
                "fund_with_commitment" => EscrowError::EscrowNotOpenForFunding,
                "batch_fund" => EscrowError::EscrowNotOpenForFunding,
                "fund_batch" => EscrowError::EscrowNotOpenForFunding,
                "update_funding_target" => EscrowError::TargetUpdateNotOpen,
                "lower_max_unique_investors" => EscrowError::CapLowerNotOpen,
                "update_maturity" => EscrowError::MaturityUpdateNotOpen,
                "cancel_funding" => EscrowError::CancelFundingNotOpen,
                "partial_settle" => EscrowError::PartialSettleNotOpen,
                "settle" => EscrowError::SettlementNotFunded,
                "withdraw" => EscrowError::WithdrawalNotFunded,
                "claim_investor_payout" => EscrowError::InvestorClaimNotSettled,
                "claim_payout_as_delegate" => EscrowError::InvestorClaimNotSettled,
                "batch_claim_investor_payouts" => EscrowError::InvestorClaimNotSettled,
                "notify_settlement" => EscrowError::InvestorClaimNotSettled,
                "refund" => EscrowError::RefundNotCancelled,
                "archive_escrow" => EscrowError::ArchiveNotTerminal,
                "clone_settled_escrow" => EscrowError::CloneNotSettled,
                "sweep_terminal_dust" => EscrowError::DustSweepNotTerminal,
                "reinvest_yield" => EscrowError::ReinvestSourceEscrowNotSettled,
                "reinvest_target_status" => EscrowError::ReinvestTargetEscrowNotFunding,
                "rotate_beneficiary" => EscrowError::RotationNotOpen,
                "update_sme_collateral_commitment" => EscrowError::CollateralUpdateAfterSettlement,
                "set_legal_hold" => EscrowError::LegalHoldSetOnTerminalEscrow,
                "propose_legal_hold" => EscrowError::LegalHoldSetOnTerminalEscrow,
                "confirm_legal_hold" => EscrowError::LegalHoldSetOnTerminalEscrow,
                _ => panic!("unhandled status-gated action {action}"),
            };
            assert_eq!(row[4], (expected as u32).to_string());
            assert_eq!(row[5], format!("{expected:?}"));

            let env = Env::default();
            let (client, admin, sme) = setup(&env);
            default_init(&client, &env, &admin, &sme);
            let investor = Address::generate(&env);
            let guardian = Address::generate(&env);
            let delegate = Address::generate(&env);
            if action == "update_sme_collateral_commitment" && status >= 2 {
                client.record_sme_collateral_commitment(&symbol_short!("USD"), &1);
            }
            if action == "claim_payout_as_delegate" {
                client.set_yield_claim_delegate(&investor, &delegate);
            }
            env.as_contract(&client.address, || {
                let mut escrow: InvoiceEscrow =
                    env.storage().instance().get(&DataKey::Escrow).unwrap();
                escrow.status = status;
                if matches!(action, "propose_legal_hold" | "confirm_legal_hold") {
                    escrow.guardian = Some(guardian.clone());
                }
                env.storage().instance().set(&DataKey::Escrow, &escrow);
                env.storage()
                    .persistent()
                    .set(&DataKey::InvestorContribution(investor.clone()), &1i128);
            });

            match action {
                "fund" => assert_contract_error(
                    client.try_fund(&investor, &1),
                    EscrowError::EscrowNotOpenForFunding,
                ),
                "fund_with_commitment" => assert_contract_error(
                    client.try_fund_with_commitment(&investor, &1, &0),
                    EscrowError::EscrowNotOpenForFunding,
                ),
                "batch_fund" => assert_contract_error(
                    client.try_batch_fund(&vec![&env, (investor.clone(), 1i128)]),
                    EscrowError::EscrowNotOpenForFunding,
                ),
                "fund_batch" => assert_contract_error(
                    client.try_fund_batch(&vec![&env, (investor.clone(), 1i128)]),
                    EscrowError::EscrowNotOpenForFunding,
                ),
                "update_funding_target" => assert_contract_error(
                    client.try_update_funding_target(&1),
                    EscrowError::TargetUpdateNotOpen,
                ),
                "lower_max_unique_investors" => assert_contract_error(
                    client.try_lower_max_unique_investors(&1),
                    EscrowError::CapLowerNotOpen,
                ),
                "update_maturity" => assert_contract_error(
                    client.try_update_maturity(&1),
                    EscrowError::MaturityUpdateNotOpen,
                ),
                "cancel_funding" => assert_contract_error(
                    client.try_cancel_funding(),
                    EscrowError::CancelFundingNotOpen,
                ),
                "partial_settle" => assert_contract_error(
                    client.try_partial_settle(&sme),
                    EscrowError::PartialSettleNotOpen,
                ),
                "settle" => assert_contract_error(
                    client.try_settle(&None),
                    EscrowError::SettlementNotFunded,
                ),
                "withdraw" => assert_contract_error(
                    client.try_withdraw(&sme),
                    EscrowError::WithdrawalNotFunded,
                ),
                "claim_investor_payout" => assert_contract_error(
                    client.try_claim_investor_payout(&investor),
                    EscrowError::InvestorClaimNotSettled,
                ),
                "claim_payout_as_delegate" => assert_contract_error(
                    client.try_claim_payout_as_delegate(&investor, &delegate),
                    EscrowError::InvestorClaimNotSettled,
                ),
                "batch_claim_investor_payouts" => assert_contract_error(
                    client.try_batch_claim_investor_payouts(&vec![&env, investor.clone()]),
                    EscrowError::InvestorClaimNotSettled,
                ),
                "notify_settlement" => assert_contract_error(
                    client.try_notify_settlement(),
                    EscrowError::InvestorClaimNotSettled,
                ),
                "refund" => assert_contract_error(
                    client.try_refund(&investor),
                    EscrowError::RefundNotCancelled,
                ),
                "archive_escrow" => assert_contract_error(
                    client.try_archive_escrow(),
                    EscrowError::ArchiveNotTerminal,
                ),
                "clone_settled_escrow" => {
                    let clone_target = deploy(&env);
                    assert_contract_error(
                        clone_target.try_clone_settled_escrow(
                            &client.address,
                            &String::from_str(&env, "MATRIX_CLONE"),
                            &1,
                        ),
                        EscrowError::CloneNotSettled,
                    )
                }
                "sweep_terminal_dust" => assert_contract_error(
                    client.try_sweep_terminal_dust(&1),
                    EscrowError::DustSweepNotTerminal,
                ),
                "reinvest_yield" => assert_contract_error(
                    client.try_reinvest_yield(&investor, &Address::generate(&env), &1),
                    EscrowError::ReinvestSourceEscrowNotSettled,
                ),
                "reinvest_target_status" => {
                    let source = deploy(&env);
                    default_init(&source, &env, &admin, &sme);
                    env.as_contract(&source.address, || {
                        let mut escrow: InvoiceEscrow =
                            env.storage().instance().get(&DataKey::Escrow).unwrap();
                        escrow.status = 2;
                        env.storage().instance().set(&DataKey::Escrow, &escrow);
                    });
                    assert_contract_error(
                        source.try_reinvest_yield(&investor, &client.address, &1),
                        EscrowError::ReinvestTargetEscrowNotFunding,
                    )
                }
                "rotate_beneficiary" => assert_contract_error(
                    client.try_rotate_beneficiary(&Address::generate(&env)),
                    EscrowError::RotationNotOpen,
                ),
                "update_sme_collateral_commitment" => assert_contract_error(
                    client.try_record_sme_collateral_commitment(&symbol_short!("USD"), &1),
                    EscrowError::CollateralUpdateAfterSettlement,
                ),
                "set_legal_hold" => assert_contract_error(
                    client.try_set_legal_hold(&true, &String::from_str(&env, "conformance")),
                    EscrowError::LegalHoldSetOnTerminalEscrow,
                ),
                "propose_legal_hold" => assert_contract_error(
                    client.try_propose_legal_hold(&admin),
                    EscrowError::LegalHoldSetOnTerminalEscrow,
                ),
                "confirm_legal_hold" => assert_contract_error(
                    client.try_confirm_legal_hold(&guardian),
                    EscrowError::LegalHoldSetOnTerminalEscrow,
                ),
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn every_public_status_gate_has_a_matrix_row() {
    let source = include_str!("../lib.rs");
    let matrix_actions: Vec<&str> = MATRIX
        .lines()
        .skip(1)
        .filter_map(|row| row.split(',').nth(2))
        .collect();

    for method in status_gated_public_methods(source) {
        assert!(
            matrix_actions.contains(&method.as_str()),
            "public status-gated method {method} is missing from the state-machine matrix"
        );
    }
}

#[test]
fn legal_lifecycle_paths_are_reachable_end_to_end() {
    let target = 100i128;

    let settled_env = Env::default();
    let (settled_client, admin, sme) = setup(&settled_env);
    let settled_token = install_stellar_asset_token(&settled_env);
    let investor = Address::generate(&settled_env);
    settled_client.init(
        &admin,
        &String::from_str(&settled_env, "MATRIX_SETTLE"),
        &sme,
        &target,
        &800i64,
        &0u64,
        &settled_token.id,
        &None,
        &Address::generate(&settled_env),
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
    );
    settled_client.fund(&investor, &target);
    assert_eq!(settled_client.get_escrow().status, 1);
    settled_token
        .stellar
        .mint(&settled_client.address, &(target + 10));
    settled_client.settle(&None);
    assert_eq!(settled_client.get_escrow().status, 2);
    settled_client.claim_investor_payout(&investor);
    assert!(settled_client.is_investor_claimed(&investor));
    settled_client.archive_escrow();
    assert_eq!(settled_client.get_escrow().status, 5);

    let cancelled_env = Env::default();
    let (cancelled_client, cancelled_admin, cancelled_sme) = setup(&cancelled_env);
    let cancelled_token = install_stellar_asset_token(&cancelled_env);
    let refunded_investor = Address::generate(&cancelled_env);
    cancelled_client.init(
        &cancelled_admin,
        &String::from_str(&cancelled_env, "MATRIX_REFUND"),
        &cancelled_sme,
        &target,
        &800i64,
        &0u64,
        &cancelled_token.id,
        &None,
        &Address::generate(&cancelled_env),
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
    );
    let partial = target / 2;
    cancelled_client.fund(&refunded_investor, &partial);
    cancelled_token
        .stellar
        .mint(&cancelled_client.address, &partial);
    cancelled_client.cancel_funding();
    assert_eq!(cancelled_client.get_escrow().status, 4);
    cancelled_client.refund(&refunded_investor);
    assert!(cancelled_client.is_investor_refunded(&refunded_investor));

    let archived_env = Env::default();
    let (archived_client, archived_admin, archived_sme) = setup(&archived_env);
    let archived_token = install_stellar_asset_token(&archived_env);
    let archived_investor = Address::generate(&archived_env);
    archived_client.init(
        &archived_admin,
        &String::from_str(&archived_env, "MATRIX_ARCHIVE"),
        &archived_sme,
        &target,
        &800i64,
        &0u64,
        &archived_token.id,
        &None,
        &Address::generate(&archived_env),
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
    );
    archived_client.fund(&archived_investor, &target);
    assert_eq!(archived_client.get_escrow().status, 1);
    archived_token
        .stellar
        .mint(&archived_client.address, &target);
    archived_client.withdraw(&archived_sme);
    assert_eq!(archived_client.get_escrow().status, 3);
    archived_client.archive_escrow();
    assert_eq!(archived_client.get_escrow().status, 5);
}
