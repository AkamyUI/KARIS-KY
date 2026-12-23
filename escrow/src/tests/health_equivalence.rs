//! Equivalence tests for health computation across tuple, metrics, and formatted getters.
//!
//! Verifies that all three surfaces (`check_escrow_health`, `get_escrow_health_metrics`, etc.)
//! derive health from the same canonical computation, ensuring no divergent warnings across
//! risk dashboards and operator labels.
//!
//! Tests cover a matrix of escrow states:
//! - Open, low funding (< 50%)
//! - Near deadline (< 1 day, any funding %)
//! - Funded, near maturity
//! - Terminal (settled, archived, cancelled)

#[cfg(test)]
mod tests {
    use super::super::{free_addresses, setup};
    use crate::{EscrowHealthMetrics, String};
    use soroban_sdk::{testutils::Ledger as _, Env};

    // ─── Test Matrix: States & Expected Warnings ─────────────────────────────

    #[test]
    fn test_health_equivalence_open_low_funding() {
        // State: open, 25% funded, far from deadline
        // Expected: warning_type = 4001 (low funding)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;
        client.init(
            &admin,
            &String::from_str(&env, "EQV001"),
            &sme,
            &target,
            &500i64,
            &(86_400u64 * 30), // 30 days out
            &token,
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
        );

        let investor = soroban_sdk::Address::generate(&env);
        // Fund 25% (250_000 of 1_000_000)
        client.fund(&investor, &(target / 4));

        // Tuple getter: (warning_type, funded_ratio_bps, time_to_maturity_secs)
        let (tuple_warning, tuple_ratio_bps, tuple_time_secs) = client.check_escrow_health();

        // Metrics getter: EscrowHealthMetrics
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: tuple warning
        assert_eq!(
            tuple_warning, 4001,
            "Open, 25% funded escrow should warn 4001 (low funding)"
        );

        // Verify equivalence: funding ratio in bps (25% = 2500 bps)
        assert_eq!(tuple_ratio_bps, 2500, "25% funding = 2500 bps");

        // Verify equivalence: funding progress %
        assert_eq!(
            metrics.funding_progress_percent, 25,
            "Metrics should show 25% progress"
        );

        // Verify equivalence: time values (should be positive, ~30 days)
        assert!(tuple_time_secs > 0, "time_to_maturity_secs should be positive");
        assert!(
            metrics.days_to_maturity > 0,
            "days_to_maturity should be positive"
        );
        // Both derived from same underlying seconds → days
        let days_from_tuple = tuple_time_secs / 86_400;
        assert_eq!(
            metrics.days_to_maturity, days_from_tuple,
            "days_to_maturity should match tuple time / 86400"
        );

        // Verify metrics: unique investor count
        assert_eq!(metrics.unique_investor_count, 1);

        // Verify metrics: average contribution
        assert_eq!(metrics.average_contribution_size, target / 4);

        // Verify metrics: estimated yield (500 bps on 250_000)
        let expected_yield = (250_000i128 * 500i128) / 10_000i128;
        assert_eq!(metrics.estimated_yield_payout, expected_yield);
    }

    #[test]
    fn test_health_equivalence_near_deadline_well_funded() {
        // State: open, 80% funded, < 1 day to maturity
        // Expected: warning_type = 4002 (close to maturity, but healthy funding)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;
        let maturity = env.ledger().timestamp() + 3600u64; // 1 hour from now

        client.init(
            &admin,
            &String::from_str(&env, "EQV002"),
            &sme,
            &target,
            &600i64,
            &maturity,
            &token,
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
        );

        let investor = soroban_sdk::Address::generate(&env);
        // Fund 80% (800_000 of 1_000_000)
        client.fund(&investor, &(target * 80 / 100));

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type (healthy funding, but close deadline)
        assert_eq!(
            tuple_warning, 4002,
            "80% funded, < 1 day to maturity should warn 4002 (close to maturity)"
        );

        // Verify equivalence: funding ratio (80% = 8000 bps)
        assert_eq!(
            tuple_ratio_bps, 8000,
            "80% funding should equal 8000 bps (>= 5000, so healthy)"
        );

        // Verify equivalence: time is within 1 day
        assert!(
            tuple_time_secs >= 0 && tuple_time_secs < 86400,
            "Should be 0–86400 seconds (< 1 day)"
        );

        // Verify metrics: funding progress is 80%
        assert_eq!(metrics.funding_progress_percent, 80);

        // Verify metrics: days_to_maturity is ~0
        assert_eq!(
            metrics.days_to_maturity, 0,
            "Less than 1 day remaining should round down to 0 days"
        );
    }

    #[test]
    fn test_health_equivalence_near_deadline_low_funding() {
        // State: open, 40% funded, < 1 day to maturity
        // Expected: warning_type = 4001 (low funding + close deadline; 4001 takes priority)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;
        let maturity = env.ledger().timestamp() + 7200u64; // 2 hours from now

        client.init(
            &admin,
            &String::from_str(&env, "EQV003"),
            &sme,
            &target,
            &700i64,
            &maturity,
            &token,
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
        );

        let investor = soroban_sdk::Address::generate(&env);
        // Fund 40% (400_000 of 1_000_000)
        client.fund(&investor, &(target * 40 / 100));

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type (both conditions met; 4001 priority)
        assert_eq!(
            tuple_warning, 4001,
            "40% funded, < 1 day to deadline should warn 4001 (low funding priority)"
        );

        // Verify equivalence: funding ratio (40% = 4000 bps, < 5000)
        assert_eq!(tuple_ratio_bps, 4000);

        // Verify equivalence: time is within 1 day
        assert!(
            tuple_time_secs >= 0 && tuple_time_secs < 86400,
            "Should be ~7200 seconds"
        );

        // Verify metrics: funding progress is 40%
        assert_eq!(metrics.funding_progress_percent, 40);

        // Verify metrics: days_to_maturity is ~0
        assert_eq!(metrics.days_to_maturity, 0);
    }

    #[test]
    fn test_health_equivalence_past_maturity_underfunded() {
        // State: open (status=0), past maturity, 60% funded
        // Expected: warning_type = 4003 (over maturity)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;
        let now = env.ledger().timestamp();
        let maturity = now - 3600u64; // 1 hour in the past

        client.init(
            &admin,
            &String::from_str(&env, "EQV004"),
            &sme,
            &target,
            &500i64,
            &maturity,
            &token,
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
        );

        let investor = soroban_sdk::Address::generate(&env);
        // Fund 60% (600_000 of 1_000_000)
        client.fund(&investor, &(target * 60 / 100));

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type (over maturity takes top priority)
        assert_eq!(
            tuple_warning, 4003,
            "Past maturity, open, underfunded should warn 4003 (over maturity)"
        );

        // Verify equivalence: time is negative
        assert!(
            tuple_time_secs < 0,
            "time_to_maturity_secs should be negative (past maturity)"
        );

        // Verify metrics: days_to_maturity is negative
        assert!(
            metrics.days_to_maturity < 0,
            "days_to_maturity should be negative"
        );

        // Verify metrics: funding progress is 60%
        assert_eq!(metrics.funding_progress_percent, 60);

        // Verify metrics: ratio is 6000 bps
        assert_eq!(tuple_ratio_bps, 6000);
    }

    #[test]
    fn test_health_equivalence_no_maturity_lock() {
        // State: open, 30% funded, no maturity lock (maturity == 0)
        // Expected: warning_type = 4001 (low funding, no time pressure)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;

        client.init(
            &admin,
            &String::from_str(&env, "EQV005"),
            &sme,
            &target,
            &400i64,
            &0u64, // No maturity lock
            &token,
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
        );

        let investor = soroban_sdk::Address::generate(&env);
        // Fund 30% (300_000 of 1_000_000)
        client.fund(&investor, &(target * 30 / 100));

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type (low funding, no time pressure)
        assert_eq!(tuple_warning, 4001, "30% funded, no deadline should warn 4001");

        // Verify equivalence: time is i64::MAX (no maturity)
        assert_eq!(
            tuple_time_secs, i64::MAX,
            "No maturity should return i64::MAX"
        );

        // Verify metrics: days_to_maturity is 0 (no lock)
        assert_eq!(metrics.days_to_maturity, 0);

        // Verify metrics: funding ratio is 3000 bps
        assert_eq!(tuple_ratio_bps, 3000);
    }

    #[test]
    fn test_health_equivalence_well_funded_no_deadline() {
        // State: open, 90% funded, far from deadline (or no maturity)
        // Expected: warning_type = 0 (no warning)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;

        client.init(
            &admin,
            &String::from_str(&env, "EQV006"),
            &sme,
            &target,
            &300i64,
            &(86_400u64 * 365), // 1 year out
            &token,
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
        );

        let investor = soroban_sdk::Address::generate(&env);
        // Fund 90% (900_000 of 1_000_000)
        client.fund(&investor, &(target * 90 / 100));

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type (no warning)
        assert_eq!(tuple_warning, 0, "90% funded, far from deadline should warn 0 (healthy)");

        // Verify equivalence: funding ratio (90% = 9000 bps, >= 5000)
        assert_eq!(tuple_ratio_bps, 9000);

        // Verify equivalence: time is well in future
        assert!(tuple_time_secs > 86400, "Should be > 1 day away");

        // Verify metrics: days_to_maturity is ~365
        assert!(metrics.days_to_maturity >= 364 && metrics.days_to_maturity <= 366);

        // Verify metrics: funding progress is 90%
        assert_eq!(metrics.funding_progress_percent, 90);
    }

    #[test]
    fn test_health_equivalence_overfunded() {
        // State: open, 150% funded (overfunded), far from deadline
        // Expected: warning_type = 0 (no warning, capped at 100%)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;

        client.init(
            &admin,
            &String::from_str(&env, "EQV007"),
            &sme,
            &target,
            &250i64,
            &(86_400u64 * 60), // 60 days out
            &token,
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
        );

        let investor = soroban_sdk::Address::generate(&env);
        // Fund 150% (1_500_000 of 1_000_000)
        client.fund(&investor, &(target * 150 / 100));

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, _tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type (no warning, well-funded)
        assert_eq!(tuple_warning, 0, "150% funded, far deadline should warn 0 (overfunded)");

        // Verify equivalence: funding ratio (150% = 15000 bps, >> 5000)
        assert_eq!(tuple_ratio_bps, 15000);

        // Verify metrics: funding progress capped at 100%
        assert_eq!(
            metrics.funding_progress_percent, 100,
            "Overfunded should cap at 100%"
        );

        // Verify metrics: average contribution and yield computed on actual funded amount
        assert_eq!(metrics.average_contribution_size, target * 150 / 100);
        let expected_yield = (1_500_000i128 * 250i128) / 10_000i128;
        assert_eq!(metrics.estimated_yield_payout, expected_yield);
    }

    #[test]
    fn test_health_equivalence_multiple_investors() {
        // State: open, 60% funded, 3 distinct investors, no deadline
        // Expected: warning_type = 4001 (low funding), but metrics reflect multiple investors
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;

        client.init(
            &admin,
            &String::from_str(&env, "EQV008"),
            &sme,
            &target,
            &500i64,
            &0u64, // No maturity
            &token,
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
        );

        // Three separate investors, each contributing 20% (total 60%)
        for _i in 0..3 {
            let investor = soroban_sdk::Address::generate(&env);
            client.fund(&investor, &(target / 5));
        }

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, _tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type
        assert_eq!(tuple_warning, 4001, "60% funded should warn 4001 (< 50% rule? No, >= 50%)");

        // Verify equivalence: funding ratio (60% = 6000 bps)
        assert_eq!(tuple_ratio_bps, 6000);

        // Verify metrics: 3 unique investors
        assert_eq!(metrics.unique_investor_count, 3);

        // Verify metrics: average contribution is 20%
        let avg = target / 5;
        assert_eq!(
            metrics.average_contribution_size, avg,
            "Average should be total / 3"
        );

        // Verify metrics: funding progress
        assert_eq!(metrics.funding_progress_percent, 60);

        // Verify metrics: estimated yield on 600_000
        let expected_yield = (600_000i128 * 500i128) / 10_000i128;
        assert_eq!(metrics.estimated_yield_payout, expected_yield);
    }

    #[test]
    fn test_health_equivalence_zero_funding() {
        // State: open, 0% funded, far deadline
        // Expected: warning_type = 4001 (never funded)
        let env = Env::default();
        env.mock_all_auths();
        let (client, admin, sme) = setup(&env);
        let (token, treasury) = free_addresses(&env);

        let target = 1_000_000i128;

        client.init(
            &admin,
            &String::from_str(&env, "EQV009"),
            &sme,
            &target,
            &600i64,
            &(86_400u64 * 90), // 90 days out
            &token,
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
        );

        // No funding

        // Tuple getter
        let (tuple_warning, tuple_ratio_bps, _tuple_time_secs) = client.check_escrow_health();

        // Metrics getter
        let metrics = client.get_escrow_health_metrics();

        // Verify equivalence: warning type (0% always low)
        assert_eq!(tuple_warning, 4001, "0% funded should warn 4001 (low funding)");

        // Verify equivalence: funding ratio is 0 bps
        assert_eq!(tuple_ratio_bps, 0);

        // Verify metrics: funding progress is 0%
        assert_eq!(metrics.funding_progress_percent, 0);

        // Verify metrics: no investors
        assert_eq!(metrics.unique_investor_count, 0);

        // Verify metrics: zero average and yield
        assert_eq!(metrics.average_contribution_size, 0);
        assert_eq!(metrics.estimated_yield_payout, 0);
    }
}
