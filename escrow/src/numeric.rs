//! Checked integer helpers shared by escrow accounting and off-chain previews.

/// Computes the investor's floor-rounded pro-rata payout from settlement inputs.
///
/// Returns `Some(0)` when there is no contribution, no settled amount, or no positive
/// principal denominator. Returns `None` when checked arithmetic overflows or when
/// the yield/fee basis-point inputs are outside `0..=10_000`.
#[doc = include_str!("numeric_examples/payout.md")]
pub fn compute_pro_rata_payout(
    contribution: i128,
    total_principal: i128,
    settled_amount: i128,
    effective_yield_bps: i64,
    fee_bps: i64,
) -> Option<i128> {
    if !(0..=10_000).contains(&effective_yield_bps)
        || !(0..=10_000).contains(&fee_bps)
    {
        return None;
    }

    if contribution == 0 || total_principal <= 0 || settled_amount == 0 {
        return Some(0);
    }

    let coupon = total_principal
        .checked_mul(effective_yield_bps as i128)?
        .checked_div(10_000)?;
    let (_, net_coupon) = apply_protocol_fee(coupon, fee_bps)?;
    let settle_pool = settled_amount.checked_add(net_coupon)?;
    if settle_pool <= 0 {
        return Some(0);
    }

    contribution
        .checked_mul(settle_pool)?
        .checked_div(total_principal)
}

/// Applies a basis-point protocol fee to a non-negative coupon.
///
/// Returns `(fee_amount, net_coupon)`, using floor division. Returns `None` for an
/// invalid fee rate or if the fee multiplication overflows.
#[doc = include_str!("numeric_examples/fee.md")]
pub fn apply_protocol_fee(gross_coupon: i128, fee_bps: i64) -> Option<(i128, i128)> {
    if gross_coupon < 0 || !(0..=10_000).contains(&fee_bps) {
        return None;
    }
    let fee_amount = gross_coupon
        .checked_mul(fee_bps as i128)?
        .checked_div(10_000)?;
    Some((fee_amount, gross_coupon.saturating_sub(fee_amount)))
}

/// Selects the best yield tier met by a lock commitment.
///
/// `tiers` contains `(minimum_lock_seconds, yield_bps)` pairs in any iterator.
#[doc = include_str!("numeric_examples/tier.md")]
pub fn select_yield_tier<I>(
    base_yield_bps: i64,
    committed_lock_secs: u64,
    tiers: I,
) -> (i64, u64)
where
    I: IntoIterator<Item = (u64, i64)>,
{
    if committed_lock_secs == 0 {
        return (base_yield_bps, 0);
    }

    let mut best_yield = base_yield_bps;
    let mut best_lock_secs = 0;
    for (min_lock_secs, yield_bps) in tiers {
        if committed_lock_secs >= min_lock_secs && yield_bps > best_yield {
            best_yield = yield_bps;
            best_lock_secs = min_lock_secs;
        }
    }
    (best_yield, best_lock_secs)
}

/// Returns the absolute difference between expected and actual yield, in basis points.
///
/// Returns `None` if the difference cannot fit in an `i64`.
#[doc = include_str!("numeric_examples/slippage.md")]
pub fn yield_slippage_deviation(expected_yield_bps: i64, actual_yield_bps: i64) -> Option<i64> {
    i64::try_from(expected_yield_bps.abs_diff(actual_yield_bps)).ok()
}
