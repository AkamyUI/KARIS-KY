# Payout computation

The helper combines the coupon, fee, and pro-rata floors used by settlement. Every operation
is checked; `None` indicates an invalid basis-point input or arithmetic overflow.

```rust
use karis_ky_escrow::numeric::compute_pro_rata_payout;

// 1,000 principal at 10% yield produces a 100 coupon. A 10% fee leaves 90,
// so the 250 contribution receives floor(250 * 1,090 / 1,000) = 272.
assert_eq!(
    compute_pro_rata_payout(250, 1_000, 1_000, 1_000, 1_000),
    Some(272)
);
assert_eq!(
    compute_pro_rata_payout(250, 1_000, 1_000, 10_001, 0),
    None
);
```

```compile_fail
use karis_ky_escrow::numeric::compute_pro_rata_payout;

// Contribution is an i128 base-unit amount, not an i64 rate.
let _ = compute_pro_rata_payout(250_i64, 1_000, 1_000, 1_000, 1_000);
```
