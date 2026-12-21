# Fee application

The fee is `floor(gross_coupon * fee_bps / 10_000)` and the net coupon is the gross coupon
minus that fee.

```rust
use karis_ky_escrow::numeric::apply_protocol_fee;

assert_eq!(apply_protocol_fee(199, 333), Some((6, 193)));
assert_eq!(apply_protocol_fee(199, 0), Some((0, 199)));
assert_eq!(apply_protocol_fee(199, 10_001), None);
```
