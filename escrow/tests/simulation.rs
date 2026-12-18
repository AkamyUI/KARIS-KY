// Simulation entrypoint tests: verify dry-run behavior without state mutations.
//
// These tests verify that:
// 1. Simulation entrypoints perform the same guard checks as actual operations
// 2. Simulation results match what actual operations would produce
// 3. No state changes occur (idempotence)
// 4. No authorization required

use karis_ky_escrow::{LiquifactEscrow, LiquifactEscrowClient};
use soroban_sdk::testutils::storage::{Instance as _, Persistent as _, Temporary as _};
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::{Address, Env, String, Vec, YieldTier};
use std::time::Instant;

// Test helpers
fn deploy(env: &Env) -> LiquifactEscrowClient<'_> {
    let id = env.register(LiquifactEscrow, ());
    LiquifactEscrowClient::new(env, &id)
}

fn setup(env: &Env) -> (LiquifactEscrowClient<'_>, Address, Address) {
    let mut ledger_info = env.ledger().get();
    ledger_info.timestamp = 12345;
    ledger_info.sequence_number = 100;
    env.ledger().set(ledger_info);
    env.mock_all_auths();
    let client = deploy(env);
    let admin = Address::generate(env);
    let sme = Address::generate(env);
    (client, admin, sme)
}

fn free_addresses(env: &Env) -> (Address, Address) {
    (Address::generate(env), Address::generate(env))
}

fn default_init(client: &LiquifactEscrowClient<'_>, env: &Env, admin: &Address, sme: &Address) {
    let (token, treasury) = free_addresses(env);
    client.init(
        admin,
        &soroban_sdk::String::from_str(env, "INV_SIM_001"),
        sme,
        &100_000_000_000i128,
        &800i64,
        &0u64,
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
        &None,
        &None,
        &None,
        &None,
    );
}

const TARGET: i128 = 100_000_000_000i128;

const BENCHMARK_INVESTOR_COUNTS: [u32; 4] = [10, 100, 256, 512];
const BENCHMARK_SEED: u64 = 42;
const BENCHMARK_CONTRIBUTION: i128 = 1_000_000;
const BENCHMARK_MATURITY: u64 = 16_000;
const BENCHMARK_COMMITMENT_LOCK_SECS: u64 = 300;
const FUND_CPU_LIMIT_PER_INVESTOR: u64 = 5_000_000;
const SETTLE_CPU_LIMIT: u64 = 50_000_000;
const CLAIM_CPU_LIMIT_PER_INVESTOR: u64 = 12_500_000;

#[derive(Clone, Copy)]
struct Scenario {
    caps: bool,
    tiers: bool,
    holds_interposed: bool,
}

const BENCHMARK_SCENARIO: Scenario = Scenario {
    caps: true,
    tiers: true,
    holds_interposed: true,
};

#[derive(Debug)]
struct PhaseMetrics {
    elapsed_micros: u128,
    cpu_instructions: u64,
    memory_bytes: u64,
    ledger_entries_before: u64,
    ledger_entries_after: u64,
}

#[derive(Debug)]
struct BenchmarkRow {
    seed: u64,
    investor_count: u32,
    scenario_mix: std::string::String,
    funding: PhaseMetrics,
    settle: PhaseMetrics,
    claims: PhaseMetrics,
}

fn ledger_entry_count(env: &Env, client: &LiquifactEscrowClient<'_>) -> u64 {
    env.as_contract(&client.address, || {
        let storage = env.storage();
        u64::from(storage.instance().all().len())
            + u64::from(storage.persistent().all().len())
            + u64::from(storage.temporary().all().len())
    })
}

fn measure_call(env: &Env, operation: impl FnOnce()) -> (u64, u64) {
    operation();
    let budget = env.cost_estimate().budget();
    (budget.cpu_instruction_cost(), budget.memory_bytes_cost())
}

fn measure_phase(
    env: &Env,
    client: &LiquifactEscrowClient<'_>,
    operation: impl FnOnce() -> (u64, u64),
) -> PhaseMetrics {
    let ledger_entries_before = ledger_entry_count(env, client);
    let started = Instant::now();
    let (cpu_instructions, memory_bytes) = operation();
    let elapsed_micros = started.elapsed().as_micros();
    let ledger_entries_after = ledger_entry_count(env, client);
    PhaseMetrics {
        elapsed_micros,
        cpu_instructions,
        memory_bytes,
        ledger_entries_before,
        ledger_entries_after,
    }
}

fn run_lifecycle_benchmark(investor_count: u32, seed: u64, scenario: Scenario) -> BenchmarkRow {
    let env = Env::default();
    env.cost_estimate().budget().reset_unlimited();
    env.mock_all_auths();

    // Address::generate is deterministic for a fresh test Env; the offset makes
    // the seed an explicit input to the generated investor set.
    for _ in 0..seed % 64 {
        let _ = Address::generate(&env);
    }

    let client = deploy(&env);
    let admin = Address::generate(&env);
    let sme = Address::generate(&env);
    let token = Address::generate(&env);
    let treasury = Address::generate(&env);
    let yield_tiers = if scenario.tiers {
        let mut tiers = Vec::new(&env);
        tiers.push_back(YieldTier {
            min_lock_secs: 100,
            yield_bps: 900,
        });
        tiers.push_back(YieldTier {
            min_lock_secs: BENCHMARK_COMMITMENT_LOCK_SECS,
            yield_bps: 1_000,
        });
        Some(tiers)
    } else {
        None
    };

    let target = i128::from(investor_count) * BENCHMARK_CONTRIBUTION;
    let unique_investor_cap = scenario.caps.then_some(investor_count);
    let per_investor_cap = scenario.caps.then_some(BENCHMARK_CONTRIBUTION);
    client.init(
        &admin,
        &String::from_str(&env, "PERF_SIM"),
        &sme,
        &target,
        &800i64,
        &BENCHMARK_MATURITY,
        &token,
        &None,
        &treasury,
        &yield_tiers,
        &None,
        &unique_investor_cap,
        &per_investor_cap,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
        &None,
    );

    let investors: std::vec::Vec<Address> = (0..investor_count)
        .map(|_| Address::generate(&env))
        .collect();

    let funding = measure_phase(&env, &client, || {
        let mut cpu = 0u64;
        let mut memory = 0u64;
        for investor in &investors {
            let (call_cpu, call_memory) = measure_call(&env, || {
                if scenario.tiers {
                    client.fund_with_commitment(
                        investor,
                        &BENCHMARK_CONTRIBUTION,
                        &BENCHMARK_COMMITMENT_LOCK_SECS,
                    );
                } else {
                    client.fund(investor, &BENCHMARK_CONTRIBUTION);
                }
            });
            cpu += call_cpu;
            memory += call_memory;
        }
        (cpu, memory)
    });

    env.ledger().set_timestamp(BENCHMARK_MATURITY + 1);
    if scenario.holds_interposed {
        client.set_legal_hold(&true, &String::from_str(&env, "benchmark funding pause"));
        client.set_legal_hold(&false, &String::from_str(&env, ""));
    }

    let settle = measure_phase(&env, &client, || measure_call(&env, || client.settle()));

    if scenario.holds_interposed {
        client.set_legal_hold(&true, &String::from_str(&env, "benchmark claim pause"));
        client.set_legal_hold(&false, &String::from_str(&env, ""));
    }

    let claims = measure_phase(&env, &client, || {
        let mut cpu = 0u64;
        let mut memory = 0u64;
        for investor in &investors {
            let (call_cpu, call_memory) =
                measure_call(&env, || client.claim_investor_payout(investor));
            cpu += call_cpu;
            memory += call_memory;
        }
        (cpu, memory)
    });

    BenchmarkRow {
        seed,
        investor_count,
        scenario_mix: format!(
            "caps_{}+tiers_{}+{}",
            if scenario.caps { "on" } else { "off" },
            if scenario.tiers { "on" } else { "off" },
            if scenario.holds_interposed {
                "holds_interposed"
            } else {
                "no_holds"
            }
        ),
        funding,
        settle,
        claims,
    }
}

fn csv_phase_columns(name: &str) -> std::string::String {
    format!(
        "{name}_elapsed_us,{name}_cpu_instructions,{name}_memory_bytes,\
         {name}_ledger_entries_before,{name}_ledger_entries_after,{name}_ledger_entries_delta"
    )
}

fn csv_phase_values(metrics: &PhaseMetrics) -> std::string::String {
    format!(
        "{},{},{},{},{},{}",
        metrics.elapsed_micros,
        metrics.cpu_instructions,
        metrics.memory_bytes,
        metrics.ledger_entries_before,
        metrics.ledger_entries_after,
        i64::try_from(metrics.ledger_entries_after).unwrap()
            - i64::try_from(metrics.ledger_entries_before).unwrap()
    )
}

fn write_benchmark_csv(rows: &[BenchmarkRow]) -> std::path::PathBuf {
    let output = std::env::var_os("PERF_CSV_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("target/perf/simulation-benchmark.csv"));
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).expect("create benchmark CSV directory");
    }

    let mut csv = format!(
        "seed,investor_count,scenario_mix,{},{},{}\n",
        csv_phase_columns("funding"),
        csv_phase_columns("settle"),
        csv_phase_columns("claims")
    );
    for row in rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{}\n",
            row.seed,
            row.investor_count,
            row.scenario_mix,
            csv_phase_values(&row.funding),
            csv_phase_values(&row.settle),
            csv_phase_values(&row.claims)
        ));
    }
    std::fs::write(&output, csv).expect("write simulation benchmark CSV");
    output
}

// ============================================================================
// Test: simulate_fund behavior and idempotence
// ============================================================================

/// Test that simulate_fund returns correct projected state without persisting changes.
#[test]
fn test_simulate_fund_partial() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    let amount = TARGET / 2;

    // Simulate the funding
    let simulated = client.simulate_fund(&investor, &amount);

    // Verify projected state
    assert_eq!(simulated.funded_amount, amount);
    assert_eq!(simulated.status, 0); // Not yet funded
    assert_eq!(simulated.amount, TARGET);

    // Verify idempotence: second simulation gives same result
    let simulated2 = client.simulate_fund(&investor, &amount);
    assert_eq!(simulated, simulated2);

    // Verify no persistence: actually fund and check it persists now
    let actual = client.fund(&investor, &amount);
    assert_eq!(actual.funded_amount, simulated.funded_amount);
}

/// Test that simulate_fund detects non-positive amounts.
#[test]
fn test_simulate_fund_zero_amount_fails() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.simulate_fund(&investor, &0i128);
    }));
    assert!(result.is_err(), "simulate_fund should reject zero amount");
}

/// Test that simulate_fund reaches funded status at target.
#[test]
fn test_simulate_fund_reaches_funded() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor1 = Address::generate(&env);
    let investor2 = Address::generate(&env);

    // Actually fund first investor
    let amount1 = TARGET * 60 / 100;
    client.fund(&investor1, &amount1);

    // Simulate second funding: reaches target
    let amount2 = TARGET * 40 / 100;
    let sim2 = client.simulate_fund(&investor2, &amount2);
    assert_eq!(sim2.funded_amount, TARGET);
    assert_eq!(sim2.status, 1); // Funded!
}

/// Test that simulate_fund is idempotent: same result on repeated calls.
#[test]
fn test_simulate_fund_idempotent() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    let amount = 25_000_000_000i128;

    let sim1 = client.simulate_fund(&investor, &amount);
    let sim2 = client.simulate_fund(&investor, &amount);
    let sim3 = client.simulate_fund(&investor, &amount);

    assert_eq!(sim1, sim2);
    assert_eq!(sim2, sim3);
}

/// Test that simulate_fund works without any authorization.
#[test]
fn test_simulate_fund_no_auth_required() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    // Clear all auths
    env.mock_auths(&[]);

    let investor = Address::generate(&env);
    let amount = 50_000_000_000i128;

    // Should succeed without auth
    let simulated = client.simulate_fund(&investor, &amount);
    assert_eq!(simulated.funded_amount, amount);
}

// ============================================================================
// Test: simulate_settle behavior and guards
// ============================================================================

/// Test that simulate_settle returns status=2 without persisting.
#[test]
fn test_simulate_settle_success() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    client.fund(&investor, &TARGET);

    // Simulate settlement
    let simulated = client.simulate_settle();

    assert_eq!(simulated.status, 2); // Settled
    assert_eq!(simulated.funded_amount, TARGET);

    // Verify persistence didn't happen
    let current = client.get_escrow();
    assert_eq!(current.status, 1); // Still funded, not settled
}

/// Test that simulate_settle rejects un-funded escrows.
#[test]
fn test_simulate_settle_requires_funded() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    // Try to settle without funding
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.simulate_settle();
    }));
    assert!(
        result.is_err(),
        "simulate_settle should fail for un-funded escrow"
    );
}

/// Test that simulate_settle respects maturity.
#[test]
fn test_simulate_settle_maturity_not_reached() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);

    let (token, treasury) = free_addresses(&env);
    client.init(
        &admin,
        &soroban_sdk::String::from_str(&env, "INV_SIM_MATURE"),
        &sme,
        &TARGET,
        &800i64,
        &99999u64, // Far in the future (beyond current ledger time of 12345)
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
        &None,
        &None,
        &None,
    );

    let investor = Address::generate(&env);
    client.fund(&investor, &TARGET);

    // Try to settle before maturity
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.simulate_settle();
    }));
    assert!(
        result.is_err(),
        "simulate_settle should fail before maturity"
    );
}

/// Test that simulate_settle is idempotent.
#[test]
fn test_simulate_settle_idempotent() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    client.fund(&investor, &TARGET);

    let sim1 = client.simulate_settle();
    let sim2 = client.simulate_settle();
    let sim3 = client.simulate_settle();

    assert_eq!(sim1, sim2);
    assert_eq!(sim2, sim3);
}

/// Test that simulate_settle works without SME auth.
#[test]
fn test_simulate_settle_no_sme_auth_required() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    client.fund(&investor, &TARGET);

    // Clear all auths
    env.mock_auths(&[]);

    // Should succeed without SME auth
    let simulated = client.simulate_settle();
    assert_eq!(simulated.status, 2);
}

// ============================================================================
// Test: simulate_claim_investor_payout behavior
// ============================================================================

/// Test that simulate_claim returns zero for non-participants.
#[test]
fn test_simulate_claim_non_participant() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    let non_participant = Address::generate(&env);

    // Fund from one investor
    client.fund(&investor, &TARGET);

    // Simulate claim for non-participant
    let payout = client.simulate_claim_investor_payout(&non_participant);
    assert_eq!(payout, 0, "non-participant should have zero payout");
}

/// Test that simulate_claim returns expected payout for valid investor.
#[test]
fn test_simulate_claim_valid_investor() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor1 = Address::generate(&env);
    let investor2 = Address::generate(&env);

    // Two equal investors
    let half = TARGET / 2;
    client.fund(&investor1, &half);
    client.fund(&investor2, &half);

    // Settle to create snapshot
    client.settle();

    // Each should get approximately half the settlement pool
    let payout1 = client.simulate_claim_investor_payout(&investor1);
    let payout2 = client.simulate_claim_investor_payout(&investor2);

    assert!(payout1 > 0, "investor1 should have positive payout");
    assert!(payout2 > 0, "investor2 should have positive payout");
    // Due to rounding, they should be equal or very close
    assert!(
        (payout1 - payout2).abs() <= 1,
        "equal investors should have equal payouts"
    );
}

/// Test that simulate_claim works without investor auth.
#[test]
fn test_simulate_claim_no_auth_required() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    client.fund(&investor, &TARGET);
    client.settle();

    // Clear all auths
    env.mock_auths(&[]);

    // Should succeed without auth
    let payout = client.simulate_claim_investor_payout(&investor);
    assert!(payout > 0);
}

/// Test that simulate_claim is idempotent.
#[test]
fn test_simulate_claim_idempotent() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    client.fund(&investor, &TARGET);
    client.settle();

    let payout1 = client.simulate_claim_investor_payout(&investor);
    let payout2 = client.simulate_claim_investor_payout(&investor);
    let payout3 = client.simulate_claim_investor_payout(&investor);

    assert_eq!(payout1, payout2);
    assert_eq!(payout2, payout3);
}

// ============================================================================
// Integration tests: simulate vs actual operation consistency
// ============================================================================

/// Test that simulate_fund result matches actual fund operation (for the escrow state).
#[test]
fn test_simulate_fund_matches_actual() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    let amount = 30_000_000_000i128;

    // Simulate
    let simulated = client.simulate_fund(&investor, &amount);

    // Perform actual funding
    let actual = client.fund(&investor, &amount);

    // Escrow state should match
    assert_eq!(simulated.funded_amount, actual.funded_amount);
    assert_eq!(simulated.status, actual.status);
    assert_eq!(simulated.amount, actual.amount);
}

/// Test that simulate_settle result matches actual settle operation.
#[test]
fn test_simulate_settle_matches_actual() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    client.fund(&investor, &TARGET);

    // Simulate
    let simulated = client.simulate_settle();

    // Perform actual settlement
    let actual = client.settle();

    // Escrow state should match
    assert_eq!(simulated.status, actual.status);
    assert_eq!(simulated.funded_amount, actual.funded_amount);
}

/// Test that simulate operations don't affect actual subsequent operations.
#[test]
fn test_simulate_does_not_affect_actual() {
    let env = Env::default();
    let (client, admin, sme) = setup(&env);
    default_init(&client, &env, &admin, &sme);

    let investor = Address::generate(&env);
    let amount = 50_000_000_000i128;

    // Simulate many times
    for _ in 0..10 {
        let _sim = client.simulate_fund(&investor, &amount);
    }

    // Get state after simulations
    let state1 = client.get_escrow();

    // Now actually fund
    client.fund(&investor, &amount);
    let state2 = client.get_escrow();

    // Verify actual fund changed the state
    assert_eq!(
        state1.funded_amount, 0,
        "simulations should not change state"
    );
    assert_eq!(
        state2.funded_amount, amount,
        "actual fund should change state"
    );
}

#[test]
#[ignore = "staged performance benchmark; run explicitly to emit CSV metrics"]
fn simulation_load_benchmark() {
    let rows: std::vec::Vec<BenchmarkRow> = BENCHMARK_INVESTOR_COUNTS
        .iter()
        .map(|count| run_lifecycle_benchmark(*count, BENCHMARK_SEED, BENCHMARK_SCENARIO))
        .collect();
    let output = write_benchmark_csv(&rows);
    println!("Simulation benchmark CSV: {}", output.display());

    for row in rows {
        let funding_limit = u64::from(row.investor_count) * FUND_CPU_LIMIT_PER_INVESTOR;
        let claims_limit = u64::from(row.investor_count) * CLAIM_CPU_LIMIT_PER_INVESTOR;
        assert!(
            row.funding.cpu_instructions <= funding_limit,
            "funding CPU exceeded per-investor limit for {} investors: actual={}, limit={}",
            row.investor_count,
            row.funding.cpu_instructions,
            funding_limit
        );
        assert!(
            row.settle.cpu_instructions <= SETTLE_CPU_LIMIT,
            "settle CPU exceeded limit for {} investors: actual={}, limit={}",
            row.investor_count,
            row.settle.cpu_instructions,
            SETTLE_CPU_LIMIT
        );
        assert!(
            row.claims.cpu_instructions <= claims_limit,
            "claim-cycle CPU exceeded per-investor limit for {} investors: actual={}, limit={}",
            row.investor_count,
            row.claims.cpu_instructions,
            claims_limit
        );
    }
}
