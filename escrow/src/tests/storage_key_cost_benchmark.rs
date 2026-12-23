//! Isolated Soroban budget costs for representative storage key/value shapes.
//!
//! Run with:
//! `cargo test -p karis_ky_escrow storage_key_access_costs -- --ignored --nocapture`
//!
//! The CSV rows report average CPU-instruction and memory-byte budget costs per
//! direct storage operation. Setup and key construction happen before each
//! measurement. The bucket key is a test-only stand-in because the active
//! `DataKey` currently has no `InvestorContributionBucket` variant.

use soroban_sdk::{contracttype, Address, Env, Vec};

const ITERATIONS: u64 = 100;

#[contracttype]
#[derive(Clone)]
enum BenchmarkBucketKey {
    InvestorContributionBucket(u32),
}

fn measure(
    storage_class: &str,
    operation: &str,
    mut access: impl FnMut(&Env),
) {
    let mut cpu_total = 0u64;
    let mut memory_total = 0u64;
    for _ in 0..ITERATIONS {
        let env = Env::default();
        access(&env);
        cpu_total += env.budget().cpu_instruction_cost();
        memory_total += env.budget().memory_bytes_cost();
    }

    let cpu_per_op = cpu_total / ITERATIONS;
    let memory_per_op = memory_total / ITERATIONS;
    std::println!(
        "storage_cost_v1,{storage_class},{operation},{cpu_per_op},{memory_per_op},{ITERATIONS}"
    );
}

#[test]
#[ignore]
fn storage_key_access_costs() {
    std::println!(
        "format,storage_class,operation,cpu_instructions_per_op,memory_bytes_per_op,iterations"
    );

    measure("scalar_instance", "read", |env| {
        env.storage().instance().set(&crate::DataKey::LegalHold, &false);
        env.budget().reset_default();
        let _: Option<bool> = env
            .storage()
            .instance()
            .get(&crate::DataKey::LegalHold);
    });
    measure("scalar_instance", "write", |env| {
        env.storage().instance().set(&crate::DataKey::LegalHold, &false);
        env.budget().reset_default();
        env.storage().instance().set(&crate::DataKey::LegalHold, &true);
    });

    measure("investor_vec_persistent", "read", |env| {
        let investor = Address::generate(env);
        let history = Vec::from_array(
            env,
            [crate::InvestorFundingRecord {
                checkpoint: soroban_sdk::symbol_short!("deposit"),
                timestamp: 1,
                amount: 100,
                cumulative_total: 100,
            }],
        );
        env.storage().persistent().set(
            &crate::DataKey::InvestorFundingHistory(investor.clone()),
            &history,
        );
        env.budget().reset_default();
        let _: Option<Vec<crate::InvestorFundingRecord>> = env.storage().persistent().get(
            &crate::DataKey::InvestorFundingHistory(investor),
        );
    });
    measure("investor_vec_persistent", "write", |env| {
        let investor = Address::generate(env);
        let history = Vec::from_array(
            env,
            [crate::InvestorFundingRecord {
                checkpoint: soroban_sdk::symbol_short!("deposit"),
                timestamp: 1,
                amount: 100,
                cumulative_total: 100,
            }],
        );
        env.storage().persistent().set(
            &crate::DataKey::InvestorFundingHistory(investor.clone()),
            &history,
        );
        env.budget().reset_default();
        env.storage().persistent().set(
            &crate::DataKey::InvestorFundingHistory(investor),
            &history,
        );
    });

    let bucket_key = BenchmarkBucketKey::InvestorContributionBucket(17);
    measure("bucket_aggregate_fixture", "read", |env| {
        env.storage().instance().set(&bucket_key, &12_345i128);
        env.budget().reset_default();
        let _: Option<i128> = env.storage().instance().get(&bucket_key);
    });
    measure("bucket_aggregate_fixture", "write", |env| {
        env.storage().instance().set(&bucket_key, &12_345i128);
        env.budget().reset_default();
        env.storage().instance().set(&bucket_key, &12_346i128);
    });

    measure("escrow_snapshot_blob", "read", |env| {
        let escrow = benchmark_escrow(env);
        env.storage().instance().set(&crate::DataKey::Escrow, &escrow);
        env.budget().reset_default();
        let _: Option<crate::InvoiceEscrow> = env
            .storage()
            .instance()
            .get(&crate::DataKey::Escrow);
    });
    measure("escrow_snapshot_blob", "write", |env| {
        let escrow = benchmark_escrow(env);
        env.storage().instance().set(&crate::DataKey::Escrow, &escrow);
        env.budget().reset_default();
        env.storage().instance().set(&crate::DataKey::Escrow, &escrow);
    });
}

fn benchmark_escrow(env: &Env) -> crate::InvoiceEscrow {
    crate::InvoiceEscrow {
        invoice_id: soroban_sdk::symbol_short!("BENCH"),
        admin: Address::generate(env),
        sme_address: Address::generate(env),
        amount: 1_000_000,
        funding_target: 1_000_000,
        funded_amount: 750_000,
        yield_bps: 800,
        maturity: 123,
        status: 1,
        guardian: None,
    }
}
