# Frontend accessibility baseline

The frontend is a static application in `frontend/` (`index.html`, `app.js`) with
component-based investor views: a position card, tier card, claim-availability
panel, and funding-progress section, plus wallet-connected action controls
(claim payout, set/revoke delegate, reinvest yield). The automated baseline is
zero axe-core violations for WCAG 2.0 A/AA, WCAG 2.1 A/AA, and WCAG 2.2 AA
rules across the following rendered states:

- loading
- empty (no position)
- healthy (active position, claim available)
- legal-hold / dispute-paused (claim blocked)
- claimed (payout already claimed)
- backend-unavailable

Run the check from the frontend project:

```sh
npm ci --prefix frontend
npm run test:a11y --prefix frontend
```

The frontend unit suite (including component state tests and mock-wallet
action tests) runs alongside the a11y suite in CI:

```sh
npm test --prefix frontend
```

## Status announcements and contrast

The live backend message is exposed as a polite status announcement. The green
page badge uses dark text to keep its text contrast above the AA threshold.
Dashboard cards and panels use semantic landmarks and labelled headings so
screen readers can navigate between position, tier, claim-availability, and
funding-progress regions.

## Interactive controls

Wallet-connected actions (claim, delegate set/revoke, reinvest) are rendered as
native buttons and form controls with:

- visible text labels and associated `aria-label`/`aria-describedby` where the
  visible label is abbreviated;
- keyboard operability with a visible focus indicator that meets the 3:1
  non-text contrast threshold;
- disabled and busy states announced via `aria-disabled` and `aria-busy`;
- typed error surfaces (not-verified, hold-blocked, slippage, wallet rejection)
  rendered as `role="alert"` regions with sufficient text contrast.

The a11y suite exercises these controls in their enabled, disabled, busy, and
error states, and asserts focus order and focus visibility for each action.

## Limitations

This is an automated baseline, not a full WCAG audit. Axe's color-contrast
rule is incomplete in jsdom because canvas rendering is unavailable; the page
badge's computed text and background colors, and the contrast of interactive
control states, are checked separately against the 4.5:1 AA threshold (3:1 for
large text and non-text UI indicators). The test also cannot assess general
visual layout, real-browser rendering, or complete keyboard and screen-reader
behavior. Manually verify keyboard operation, visible focus, and contrast in a
browser for any new interactive or investor-specific views before merging.