# Yield slippage

Slippage is the absolute yield difference in basis points.

```rust
use karis_ky_escrow::numeric::yield_slippage_deviation;

assert_eq!(yield_slippage_deviation(250, 350), Some(100));
assert_eq!(yield_slippage_deviation(350, 250), Some(100));
assert_eq!(yield_slippage_deviation(i64::MIN, i64::MAX), None);
```
