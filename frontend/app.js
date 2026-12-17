const BACKEND_URL = window.__BACKEND_URL__ || 'http://127.0.0.1:8000';

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

const BPS_DENOMINATOR = 10000n;

function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function toBigInt(value, fallback = 0n) {
  if (typeof value === 'bigint') return value;
  if (typeof value === 'number' && Number.isFinite(value)) return BigInt(Math.trunc(value));
  if (typeof value === 'string' && /^-?\d+$/.test(value.trim())) return BigInt(value.trim());
  return fallback;
}

/**
 * Format a base-unit integer amount with explicit rounding.
 * Rounding is half-up on the smallest displayed unit, matching
 * docs/escrow-numeric-model.md (all pro-rata math is integer base units).
 */
function formatAmount(baseUnits, { decimals = 7, symbol = '' } = {}) {
  const value = toBigInt(baseUnits);
  const negative = value < 0n;
  const abs = negative ? -value : value;
  const scale = 10n ** BigInt(decimals);
  const whole = abs / scale;
  const remainder = abs % scale;
  const fraction = remainder.toString().padStart(decimals, '0').replace(/0+$/, '');
  const body = fraction ? `${whole}.${fraction}` : `${whole}`;
  return `${negative ? '-' : ''}${body}${symbol ? ` ${symbol}` : ''}`;
}

/**
 * Pro-rata payout projection using the documented integer model:
 *   payout = contribution * effectiveYieldBps / 10000
 * Rounded half-up to the nearest base unit (explicit rounding).
 */
function projectPayout(contribution, effectiveYieldBps) {
  const contributionUnits = toBigInt(contribution);
  const bps = toBigInt(effectiveYieldBps);
  const numerator = contributionUnits * bps;
  const payout = (numerator + BPS_DENOMINATOR / 2n) / BPS_DENOMINATOR;
  return payout;
}

function formatCountdown(msRemaining) {
  if (msRemaining <= 0) return 'Available now';
  const totalSeconds = Math.floor(msRemaining / 1000);
  const days = Math.floor(totalSeconds / 86400);
  const hours = Math.floor((totalSeconds % 86400) / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const parts = [];
  if (days) parts.push(`${days}d`);
  if (hours || days) parts.push(`${hours}h`);
  if (minutes || hours || days) parts.push(`${minutes}m`);
  parts.push(`${seconds}s`);
  return `Available in ${parts.join(' ')}`;
}

// ---------------------------------------------------------------------------
// Freeze status (existing behaviour, preserved)
// ---------------------------------------------------------------------------

function renderFreezeStatus(status) {
  if (
    typeof status?.legal_hold_active !== 'boolean'
    || typeof status?.dispute_paused !== 'boolean'
  ) {
    throw new Error('Backend returned an invalid escrow freeze status.');
  }

  const alerts = [];

  if (status.legal_hold_active) {
    alerts.push(`
      <div class="freeze-alert legal-hold" role="status">
        <strong>Legal hold active</strong>
        <p>Blocked operations: funding (including committed funding), settlement, SME withdrawal, investor payout claims, and terminal dust sweep.</p>
      </div>
    `);
  }

  if (status.dispute_paused) {
    alerts.push(`
      <div class="freeze-alert dispute-pause" role="status">
        <strong>Dispute pause active</strong>
        <p>Blocked operations: funding, settlement, SME withdrawal, and investor payout claims.</p>
      </div>
    `);
  }

  return alerts.length
    ? alerts.join('')
    : '<p class="freeze-clear">No active legal hold or dispute pause.</p>';
}

// ---------------------------------------------------------------------------
// Dashboard components
// ---------------------------------------------------------------------------

const PROJECTION_DISCLAIMER =
  'Projections are estimates computed with integer base-unit arithmetic and half-up rounding '
  + 'per docs/escrow-numeric-model.md. Actual payouts may differ with settlement timing and fees.';

function renderLoadingState(label) {
  return `
    <div class="component-state loading" role="status" aria-live="polite" aria-busy="true">
      <span class="spinner" aria-hidden="true"></span>
      <span>Loading ${escapeHtml(label)}…</span>
    </div>
  `;
}

function renderEmptyState(label) {
  return `
    <div class="component-state empty" role="status">
      <p>No ${escapeHtml(label)} available yet.</p>
    </div>
  `;
}

function renderErrorState(label, message) {
  return `
    <div class="component-state error" role="alert">
      <p>Unable to load ${escapeHtml(label)}: ${escapeHtml(message)}</p>
    </div>
  `;
}

function renderPositionCard(state) {
  const heading = '<h2 id="position-card-title">Your position</h2>';
  if (state.status === 'loading') {
    return `<section class="card position-card" aria-labelledby="position-card-title">${heading}${renderLoadingState('position')}</section>`;
  }
  if (state.status === 'error') {
    return `<section class="card position-card" aria-labelledby="position-card-title">${heading}${renderErrorState('position', state.error)}</section>`;
  }
  const position = state.data;
  if (!position) {
    return `<section class="card position-card" aria-labelledby="position-card-title">${heading}${renderEmptyState('position')}</section>`;
  }

  const contribution = formatAmount(position.contribution, { symbol: position.assetSymbol || '' });
  const tier = position.effectiveYieldTier ?? position.tier ?? '—';

  return `
    <section class="card position-card" aria-labelledby="position-card-title">
      ${heading}
      <dl class="metric-list">
        <div class="metric">
          <dt>Contribution</dt>
          <dd data-testid="position-contribution">${escapeHtml(contribution)}</dd>
        </div>
        <div class="metric">
          <dt>Effective yield tier</dt>
          <dd data-testid="position-tier">${escapeHtml(tier)}</dd>
        </div>
      </dl>
    </section>
  `;
}

function renderTierCard(state) {
  const heading = '<h2 id="tier-card-title">Yield tier</h2>';
  if (state.status === 'loading') {
    return `<section class="card tier-card" aria-labelledby="tier-card-title">${heading}${renderLoadingState('tier')}</section>`;
  }
  if (state.status === 'error') {
    return `<section class="card tier-card" aria-labelledby="tier-card-title">${heading}${renderErrorState('tier', state.error)}</section>`;
  }
  const tier = state.data;
  if (!tier) {
    return `<section class="card tier-card" aria-labelledby="tier-card-title">${heading}${renderEmptyState('tier')}</section>`;
  }

  const expectedBps = toBigInt(tier.expectedYieldBps);
  const effectiveBps = toBigInt(tier.effectiveYieldBps);
  const slippageBps = expectedBps - effectiveBps;
  const slippageIndicator = slippageBps > 0n
    ? `<span class="slippage-indicator negative" data-testid="tier-slippage">Slippage: -${escapeHtml(slippageBps.toString())} bps</span>`
    : '<span class="slippage-indicator none" data-testid="tier-slippage">No slippage</span>';

  return `
    <section class="card tier-card" aria-labelledby="tier-card-title">
      ${heading}
      <dl class="metric-list">
        <div class="metric">
          <dt>Expected yield</dt>
          <dd data-testid="tier-expected">${escapeHtml((Number(expectedBps) / 100).toFixed(2))}%</dd>
        </div>
        <div class="metric">
          <dt>Effective yield</dt>
          <dd data-testid="tier-effective">${escapeHtml((Number(effectiveBps) / 100).toFixed(2))}%</dd>
        </div>
      </dl>
      ${slippageIndicator}
    </section>
  `;
}

function renderClaimAvailabilityPanel(state, now = Date.now()) {
  const heading = '<h2 id="claim-panel-title">Claim availability</h2>';
  if (state.status === 'loading') {
    return `<section class="card claim-panel" aria-labelledby="claim-panel-title">${heading}${renderLoadingState('claim availability')}</section>`;
  }
  if (state.status === 'error') {
    return `<section class="card claim-panel" aria-labelledby="claim-panel-title">${heading}${renderErrorState('claim availability', state.error)}</section>`;
  }
  const claim = state.data;
  if (!claim) {
    return `<section class="card claim-panel" aria-labelledby="claim-panel-title">${heading}${renderEmptyState('claim availability')}</section>`;
  }

  const freeze = state.freeze || { legal_hold_active: false, dispute_paused: false };
  const blocked = freeze.legal_hold_active || freeze.dispute_paused;
  const claimNotBefore = claim.claim_not_before ? Date.parse(claim.claim_not_before) : null;
  const msRemaining = claimNotBefore ? claimNotBefore - now : 0;
  const settled = Boolean(claim.settled);
  const claimed = Boolean(claim.claimed);

  let statusText;
  let statusClass;
  if (claimed) {
    statusText = 'Payout claimed';
    statusClass = 'claimed';
  } else if (freeze.legal_hold_active) {
    statusText = 'Blocked by legal hold';
    statusClass = 'blocked';
  } else if (freeze.dispute_paused) {
    statusText = 'Blocked by dispute pause';
    statusClass = 'blocked';
  } else if (!settled) {
    statusText = 'Awaiting settlement';
    statusClass = 'pending';
  } else if (msRemaining > 0) {
    statusText = formatCountdown(msRemaining);
    statusClass = 'pending';
  } else {
    statusText = 'Available now';
    statusClass = 'available';
  }

  const claimable = !claimed && !blocked && settled && msRemaining <= 0;

  return `
    <section class="card claim-panel" aria-labelledby="claim-panel-title">
      ${heading}
      <p class="claim-status ${statusClass}" data-testid="claim-status" role="status">${escapeHtml(statusText)}</p>
      <dl class="metric-list">
        <div class="metric">
          <dt>Settlement state</dt>
          <dd data-testid="claim-settlement">${settled ? 'Settled' : 'Not settled'}</dd>
        </div>
        <div class="metric">
          <dt>Claim not before</dt>
          <dd data-testid="claim-not-before">${escapeHtml(claim.claim_not_before || '—')}</dd>
        </div>
      </dl>
      <button type="button" class="action-button" data-action="claim" ${claimable ? '' : 'disabled'} aria-disabled="${claimable ? 'false' : 'true'}">Claim payout</button>
    </section>
  `;
}

function renderFundingProgress(state) {
  const heading = '<h2 id="funding-progress-title">Funding progress</h2>';
  if (state.status === 'loading') {
    return `<section class="card funding-progress" aria-labelledby="funding-progress-title">${heading}${renderLoadingState('funding progress')}</section>`;
  }
  if (state.status === 'error') {
    return `<section class="card funding-progress" aria-labelledby="funding-progress-title">${heading}${renderErrorState('funding progress', state.error)}</section>`;
  }
  const progress = state.data;
  if (!progress) {
    return `<section class="card funding-progress" aria-labelledby="funding-progress-title">${heading}${renderEmptyState('funding progress')}</section>`;
  }

  const funded = toBigInt(progress.fundedAmount);
  const target = toBigInt(progress.targetAmount);
  const pct = target > 0n ? Number((funded * 10000n) / target) / 100 : 0;
  const clampedPct = Math.max(0, Math.min(100, pct));

  return `
    <section class="card funding-progress" aria-labelledby="funding-progress-title">
      ${heading}
      <div class="progress-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${clampedPct.toFixed(2)}" aria-label="Funding progress">
        <div class="progress-fill" style="width: ${clampedPct.toFixed(2)}%"></div>
      </div>
      <p data-testid="funding-progress-text">${escapeHtml(formatAmount(funded))} of ${escapeHtml(formatAmount(target))} funded (${clampedPct.toFixed(2)}%)</p>
    </section>
  `;
}

function renderPayoutProjection(contribution, effectiveYieldBps) {
  const payout = projectPayout(contribution, effectiveYieldBps);
  return `
    <section class="card payout-projection" aria-labelledby="projection-title">
      <h2 id="projection-title">Projected payout</h2>
      <p data-testid="projection-amount">${escapeHtml(formatAmount(payout))}</p>
      <p class="disclaimer" data-testid="projection-disclaimer">${escapeHtml(PROJECTION_DISCLAIMER)}</p>
    </section>
  `;
}

// ---------------------------------------------------------------------------
// Wallet adapter (public-key + signing delegation only; no secrets)
// ---------------------------------------------------------------------------

function createMockWallet({ publicKey = 'GMOCKPUBLICKEY0000000000000000000000000000000000000000', behavior = 'success' } = {}) {
  const submissions = [];
  return {
    id: 'mock',
    async isConnected() { return true; },
    async getPublicKey() { return publicKey; },
    async signAndSubmit(tx) {
      if (behavior === 'reject') {
        const err = new Error('User rejected the request');
        err.code = 'USER_REJECTED';
        throw err;
      }
      if (behavior === 'not-verified') {
        const err = new Error('Investor is not verified');
        err.code = 'NOT_VERIFIED';
        throw err;
      }
      if (behavior === 'hold-blocked') {
        const err = new Error('Operation blocked by legal hold');
        err.code = 'HOLD_BLOCKED';
        throw err;
      }
      if (behavior === 'slippage') {
        const err = new Error('Slippage tolerance exceeded');
        err.code = 'SLIPPAGE_EXCEEDED';
        throw err;
      }
      const hash = `mock-tx-${submissions.length + 1}`;
      submissions.push({ tx, hash });
      return { hash };
    },
    getSubmissions() { return submissions.slice(); }
  };
}

function createFreighterWallet() {
  return {
    id: 'freighter',
    async isConnected() {
      return typeof window !== 'undefined' && Boolean(window.freighterApi);
    },
    async getPublicKey() {
      if (!window.freighterApi) throw new Error('Freighter wallet not available');
      return window.freighterApi.getPublicKey();
    },
    async signAndSubmit(tx) {
      if (!window.freighterApi) throw new Error('Freighter wallet not available');
      const signed = await window.freighterApi.signTransaction(tx, { network: 'TESTNET' });
      return { hash: signed };
    }
  };
}

// ---------------------------------------------------------------------------
// Typed error surfaces (mirrors sdk-ts/src/client.ts error map)
// ---------------------------------------------------------------------------

const SDK_ERROR_MESSAGES = {
  USER_REJECTED: 'Transaction was rejected in your wallet.',
  NOT_VERIFIED: 'Your investor account is not verified for this action.',
  HOLD_BLOCKED: 'This action is blocked by an active legal hold or dispute pause.',
  SLIPPAGE_EXCEEDED: 'Slippage tolerance exceeded; adjust the amount and retry.',
  INSUFFICIENT_FUNDS: 'Insufficient balance for this action.',
  UNKNOWN: 'The transaction could not be completed.'
};

function renderTypedError(error) {
  const code = error?.code && SDK_ERROR_MESSAGES[error.code] ? error.code : 'UNKNOWN';
  return `
    <div class="tx-error" role="alert" data-error-code="${escapeHtml(code)}">
      <strong>${escapeHtml(code)}</strong>
      <p>${escapeHtml(SDK_ERROR_MESSAGES[code])}</p>
    </div>
  `;
}

// ---------------------------------------------------------------------------
// Mutating flows: claim, delegate set/revoke, reinvest
// ---------------------------------------------------------------------------

async function pollTransactionStatus(hash, { fetchImpl = fetch, backendUrl = BACKEND_URL, attempts = 10, intervalMs = 500 } = {}) {
  for (let i = 0; i < attempts; i += 1) {
    const response = await fetchImpl(`${backendUrl}/api/transactions/${encodeURIComponent(hash)}`);
    if (response.ok) {
      const payload = await response.json();
      if (payload.status === 'confirmed' || payload.status === 'failed') return payload;
    }
    await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
  return { status: 'pending', hash };
}

function preflightValidate(action, params, limits = {}) {
  if (action === 'claim' && limits.claimable === false) {
    const err = new Error('Claim not available');
    err.code = 'HOLD_BLOCKED';
    throw err;
  }
  if (action === 'reinvest' && limits.maxReinvest && toBigInt(params.amount) > toBigInt(limits.maxReinvest)) {
    const err = new Error('Reinvest amount exceeds limit');
    err.code = 'SLIPPAGE_EXCEEDED';
    throw err;
  }
  if (action === 'delegate' && params.address && !/^G[A-Z0-9]{55}$/.test(params.address)) {
    const err = new Error('Invalid delegate address');
    err.code = 'UNKNOWN';
    throw err;
  }
}

async function executeFlow(action, params, { wallet, limits = {}, fetchImpl = fetch, backendUrl = BACKEND_URL } = {}) {
  try {
    preflightValidate(action, params, limits);
    const publicKey = await wallet.getPublicKey();
    const tx = { action, params, publicKey };
    const { hash } = await wallet.signAndSubmit(tx);
    const status = await pollTransactionStatus(hash, { fetchImpl, backendUrl });
    return { ok: true, hash, status };
  } catch (error) {
    return { ok: false, error };
  }
}

// ---------------------------------------------------------------------------
// Dashboard orchestration
// ---------------------------------------------------------------------------

async function fetchJson(url, fetchImpl = fetch) {
  const response = await fetchImpl(url);
  if (!response.ok) throw new Error(`Request failed (${response.status})`);
  return response.json();
}

async function loadDashboard({ fetchImpl = fetch, backendUrl = BACKEND_URL, now = Date.now() } = {}) {
  const container = document.getElementById('dashboard');
  if (!container) return;

  const sections = {
    position: { status: 'loading' },
    tier: { status: 'loading' },
    claim: { status: 'loading' },
    funding: { status: 'loading' }
  };

  const render = () => {
    container.innerHTML = [
      renderPositionCard(sections.position),
      renderTierCard(sections.tier),
      renderClaimAvailabilityPanel(sections.claim, now),
      renderFundingProgress(sections.funding)
    ].join('');
  };
  render();

  const loaders = [
    ['position', `${backendUrl}/api/investor/position`],
    ['tier', `${backendUrl}/api/investor/tier`],
    ['claim', `${backendUrl}/api/investor/claim-availability`],
    ['funding', `${backendUrl}/api/funding/progress`]
  ];

  await Promise.all(loaders.map(async ([key, url]) => {
    try {
      sections[key] = { status: 'ready', data: await fetchJson(url, fetchImpl) };
    } catch (error) {
      sections[key] = { status: 'error', error: String(error.message ?? error) };
    }
    render();
  }));
}

async function loadStatus() {
  const statusEl = document.getElementById('status');

  try {
    const response = await fetch(`${BACKEND_URL}/api/health`);
    if (!response.ok) {
      throw new Error(`Backend health request failed (${response.status}).`);
    }

    const payload = await response.json();
    statusEl.replaceChildren();
    const contracts = Array.isArray(payload.contracts) ? payload.contracts.join(', ') : '';
    for (const [label, value] of [
      ['Backend status:', payload.status],
      ['Service:', payload.service],
      ['Contracts:', contracts]
    ]) {
      const strong = document.createElement('strong');
      strong.textContent = label;
      statusEl.append(strong, document.createTextNode(` ${String(value ?? '')}`));
      if (label !== 'Contracts:') statusEl.append(document.createElement('br'));
    }
  } catch (error) {
    statusEl.textContent = `Unable to connect to backend: ${String(error.message ?? error)}`;
  }

  const freezeStatusEl = document.getElementById('freeze-status');
  try {
    const response = await fetch(`${BACKEND_URL}/api/escrow-status`);
    if (!response.ok) {
      throw new Error(`Backend freeze-status request failed (${response.status}).`);
    }

    freezeStatusEl.innerHTML = renderFreezeStatus(await response.json());
  } catch (error) {
    freezeStatusEl.textContent = `Freeze status unavailable. ${error.message}`;
  }
}

if (typeof document !== 'undefined') {
  loadStatus();
  loadDashboard();
}

if (typeof module !== 'undefined' && module.exports) {
  module.exports = {
    renderFreezeStatus,
    renderPositionCard,
    renderTierCard,
    renderClaimAvailabilityPanel,
    renderFundingProgress,
    renderPayoutProjection,
    renderTypedError,
    projectPayout,
    formatAmount,
    formatCountdown,
    createMockWallet,
    createFreighterWallet,
    preflightValidate,
    executeFlow,
    pollTransactionStatus,
    loadDashboard,
    SDK_ERROR_MESSAGES,
    PROJECTION_DISCLAIMER
  };
}
