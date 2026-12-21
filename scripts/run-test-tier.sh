#!/usr/bin/env bash
set -euo pipefail

tier="${1:-}"
if (($# > 0)); then
    shift
fi

fast_skip_filters=(
    "tests::chaos::"
    "tests::properties::"
    "tests::properties_funding::"
    "tests::settle_gas_benchmark::"
    "tests::sharding_aggregate_benchmark::"
    "tests::storage_key_cost_benchmark::"
    "benchmark_"
    "bench_"
    "prop_"
)

fast_test_args=()
for filter in "${fast_skip_filters[@]}"; do
    fast_test_args+=(--skip "$filter")
done

case "$tier" in
    fast)
        if [[ "${1:-}" == "--coverage" ]]; then
            shift
            cargo llvm-cov --workspace --lib --bins "$@" -- "${fast_test_args[@]}"
        else
            if (($# > 0)); then
                echo "usage: $0 fast [--coverage [cargo-llvm-cov options...]]" >&2
                exit 2
            fi
            cargo test -p karis_ky_escrow --lib -- "${fast_test_args[@]}"
            cargo test -p repl-cli
        fi
        ;;
    slow)
        if (($# > 0)); then
            echo "usage: $0 slow" >&2
            exit 2
        fi
        cargo test --workspace
        for benchmark in \
            tests::settle_gas_benchmark::settle_gas_scaling_curve \
            tests::batch_claim::benchmark_batch_claim_budget \
            tests::batch_claim::benchmark_max_batch_within_budget \
            tests::funding::bench_batch_fund_50_entries_worst_case \
            tests::storage_key_cost_benchmark::storage_key_access_costs; do
            cargo test --release -p karis_ky_escrow --lib "$benchmark" -- \
                --ignored --nocapture
        done
        ;;
    *)
        echo "usage: $0 {fast|slow} [--coverage [cargo-llvm-cov options...]]" >&2
        exit 2
        ;;
esac
