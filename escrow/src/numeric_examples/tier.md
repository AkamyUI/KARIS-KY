# Tier selection

The highest-yield tier whose minimum lock is met applies. Equal-to-base tiers do not
replace the base-yield result.

```rust
use karis_ky_escrow::numeric::select_yield_tier;

let tiers = [(3_600, 500), (86_400, 800)];
assert_eq!(select_yield_tier(250, 7_200, tiers), (500, 3_600));
assert_eq!(select_yield_tier(250, 100, tiers), (250, 0));
assert_eq!(select_yield_tier(250, 0, tiers), (250, 0));
```
