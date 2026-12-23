//! Tests for the decimals-aware dust-sweep ceiling (issue #1041).
//!
//! The effective per-call sweep ceiling is derived from the cached funding-token
//! decimals: `min(max(10^decimals / 1000, 1), MAX_DUST_SWEEP_AMOUNT)`.
//! These tests cover typical decimals, hostile decimals (0 and huge), overflow
//! handling, exact boundary behaviour (ceiling vs ceiling + 1), and the no-cache
//! fallback to the absolute backstop.

use super::{assert_contract_error, setup};
use crate::{
    dust_sweep_ceiling_for_decimals, DataKey, EscrowError, LiquifactEscrowClient,
    TokenMetadataCache, MAX_DUST_SWEEP_AMOUNT,
};
use soroban_sdk::{
    testutils::Address as _,
    token::{StellarAssetClient, TokenClient},
    Address, Env, String,
};

/// Deploy an escrow bound to a Stellar asset token with the requested decimals.
fn deploy_with_decimals<'a>(
    env: &'a Env,
    decimals: u32,
    invoice_id: &str,
) -> (
    LiquifactEscrowClient<'a>,
    Address,
    Address,
    Address,
    TokenClient<'a>,
    StellarAssetClient<'a>,
) {
    env.mock_all_auths();
    let sac = env.register_stellar_asset_contract_v2(Address::generate(env));
    let token_id = sac.address();
    let token = TokenClient::new(env, &token_id);
    let stellar = StellarAssetClient::new(env, &token_id);
    stellar.set_decimals(&decimals);

    let (client, admin, sme) = setup(env);
    let treasury = Address::generate(env);
    client.init(
        &admin,
        &String::from_str(env, invoice_id),
        &sme,
        &100i128,
        &800i64,
        &0u64,
        &token_id,
        &None,
        &treasury,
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

    // Fund to target and settle so the escrow is terminal and sweepable.
    let investor = Address::generate(env);
    client.fund(&investor, &100i128);
    client.settle();

    (client, admin, sme, token_id, token, stellar)
}

// ─────────────────────────────────────────────────────────────────────────────
// Pure ceiling function
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn ceiling_typical_stellar_decimals() {
    // 7-decimal asset (e.g. Stellar USDC): 10_000_000 / 1000 = 10_000 base units.
    assert_eq!(dust_sweep_ceiling_for_decimals(7), 10_000);
    // 6-decimal asset: 1_000_000 / 1000 = 1_000 base units.
    assert_eq!(dust_sweep_ceiling_for_decimals(6), 1_000);
    // 3 decimals: 1_000 / 1000 = 1.
    assert_eq!(dust_sweep_ceiling_for_decimals(3), 1);
}

#[test]
fn ceiling_low_decimals_clamp_to_one_unit() {
    assert_eq!(dust_sweep_ceiling_for_decimals(0), 1);
    assert_eq!(dust_sweep_ceiling_for_decimals(1), 1);
    assert_eq!(dust_sweep_ceiling_for_decimals(2), 1);
}

#[test]
fn ceiling_high_and_hostile_decimals_clamp_to_backstop() {
    // 12 decimals: 10^12 / 1000 = 10^9 > MAX_DUST_SWEEP_AMOUNT.
    assert_eq!(dust_sweep_ceiling_for_decimals(12), MAX_DUST_SWEEP_AMOUNT);
    assert_eq!(dust_sweep_ceiling_for_decimals(38), MAX_DUST_SWEEP_AMOUNT);
    // Overflow of 10^decimals for decimals >= 39 falls back to the backstop.
    assert_eq!(dust_sweep_ceiling_for_decimals(39), MAX_DUST_SWEEP_AMOUNT);
    assert_eq!(dust_sweep_ceiling_for_decimals(255), MAX_DUST_SWEEP_AMOUNT);
    assert_eq!(
        dust_sweep_ceiling_for_decimals(u32::MAX),
        MAX_DUST_SWEEP_AMOUNT
    );
}

#[test]
fn ceiling_is_always_positive_and_bounded() {
    for decimals in [0u32, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 18, 30, 39, 100] {
        let ceiling = dust_sweep_ceiling_for_decimals(decimals);
        assert!(ceiling >= 1, "ceiling must be positive for {decimals}");
        assert!(
            ceiling <= MAX_DUST_SWEEP_AMOUNT,
            "ceiling must not exceed backstop for {decimals}"
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Integration: typical decimals, boundary at ceiling and ceiling + 1
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn sweep_accepts_exact_ceiling_and_rejects_ceiling_plus_one_for_7_decimals() {
    let env = Env::default();
    let (client, _admin, _sme, _token_id, _token, stellar) = deploy_with_decimals(&env, 7, "DSC7");
    let ceiling = dust_sweep_ceiling_for_decimals(7);

    // Mint enough for both the rejected attempt and the accepted sweep.
    stellar.mint(&client.address, &(ceiling + 10));

    // ceiling + 1 is rejected with the typed max error.
    assert_contract_error(
        client.try_sweep_terminal_dust(&(ceiling + 1)),
        EscrowError::SweepAmountExceedsMax,
    );

    // Exact ceiling is accepted; rejected attempt above did not mutate state.
    let swept = client.sweep_terminal_dust(&ceiling);
    assert_eq!(swept, ceiling);
}

#[test]
fn sweep_accepts_exact_ceiling_and_rejects_ceiling_plus_one_for_6_decimals() {
    let env = Env::default();
    let (client, _admin, _sme, _token_id, _token, stellar) = deploy_with_decimals(&env, 6, "DSC6");
    let ceiling = dust_sweep_ceiling_for_decimals(6);

    stellar.mint(&client.address, &(ceiling + 10));

    assert_contract_error(
        client.try_sweep_terminal_dust(&(ceiling + 1)),
        EscrowError::SweepAmountExceedsMax,
    );

    let swept = client.sweep_terminal_dust(&ceiling);
    assert_eq!(swept, ceiling);
}

// ─────────────────────────────────────────────────────────────────────────────
// Integration: hostile decimals (zero and huge)
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn sweep_zero_decimal_token_uses_minimum_one_unit_ceiling() {
    let env = Env::default();
    let (client, _admin, _sme, _token_id, _token, stellar) = deploy_with_decimals(&env, 0, "DSC0");
    let ceiling = dust_sweep_ceiling_for_decimals(0);
    assert_eq!(ceiling, 1);

    stellar.mint(&client.address, &10);

    assert_contract_error(
        client.try_sweep_terminal_dust(&2),
        EscrowError::SweepAmountExceedsMax,
    );
    assert_eq!(client.sweep_terminal_dust(&1), 1);
}

#[test]
fn sweep_huge_decimal_token_uses_absolute_backstop() {
    let env = Env::default();
    let (client, _admin, _sme, _token_id, _token, stellar) =
        deploy_with_decimals(&env, 50, "DSC50");
    let ceiling = dust_sweep_ceiling_for_decimals(50);
    assert_eq!(ceiling, MAX_DUST_SWEEP_AMOUNT);

    stellar.mint(&client.address, &(MAX_DUST_SWEEP_AMOUNT + 10));

    assert_contract_error(
        client.try_sweep_terminal_dust(&(MAX_DUST_SWEEP_AMOUNT + 1)),
        EscrowError::SweepAmountExceedsMax,
    );
    assert_eq!(
        client.sweep_terminal_dust(&MAX_DUST_SWEEP_AMOUNT),
        MAX_DUST_SWEEP_AMOUNT
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Integration: absent cache falls back to MAX_DUST_SWEEP_AMOUNT
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn sweep_without_cached_metadata_falls_back_to_backstop() {
    let env = Env::default();
    // 12 decimals would otherwise clamp to the backstop too; choose 7 decimals so
    // the fallback difference is observable.
    let (client, _admin, _sme, _token_id, _token, stellar) = deploy_with_decimals(&env, 7, "DSCNC");

    // Remove the cached token metadata to emulate a legacy instance.
    env.as_contract(&client.address, || {
        env.storage()
            .instance()
            .remove(&DataKey::TokenMetadataCache);
    });
    assert!(client.get_token_metadata_cache().is_none());

    stellar.mint(&client.address, &MAX_DUST_SWEEP_AMOUNT);

    // With no cache the absolute backstop applies, not the 7-decimal ceiling.
    let swept = client.sweep_terminal_dust(&MAX_DUST_SWEEP_AMOUNT);
    assert_eq!(swept, MAX_DUST_SWEEP_AMOUNT);
}

#[test]
fn revalidated_cache_updates_ceiling() {
    let env = Env::default();
    let (client, _admin, _sme, _token_id, _token, stellar) = deploy_with_decimals(&env, 7, "DSCRV");
    stellar.mint(&client.address, &(MAX_DUST_SWEEP_AMOUNT + 10));

    // Cache says 7 decimals -> ceiling 10_000.
    assert_eq!(client.get_token_metadata_cache().unwrap().decimals, 7);
    assert_contract_error(
        client.try_sweep_terminal_dust(&20_000),
        EscrowError::SweepAmountExceedsMax,
    );

    // Simulate a token whose decimals are now 12; revalidate refreshes the cache.
    stellar.set_decimals(&12);
    let cache = client.revalidate_token_cache();
    assert_eq!(cache.decimals, 12);

    // Bind the returned type to prove the getter shape remains stable.
    let typed: TokenMetadataCache = cache;
    assert_eq!(typed.decimals, 12);

    // New ceiling is the backstop, so 20_000 is now allowed.
    assert_eq!(client.sweep_terminal_dust(&20_000), 20_000);
}
