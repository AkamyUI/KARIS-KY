import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('./app.js', import.meta.url), 'utf8');
const context = {};
vm.runInNewContext(source, context);

test('renders legal-hold status and the blocked operations', () => {
  const html = context.renderFreezeStatus({
    legal_hold_active: true,
    dispute_paused: false,
  });

  assert.match(html, /Legal hold active/);
  assert.match(html, /funding \(including committed funding\)/);
  assert.match(html, /settlement, SME withdrawal, investor payout claims, and terminal dust sweep/);
  assert.doesNotMatch(html, /Dispute pause active/);
});

test('renders dispute-pause status and the blocked operations', () => {
  const html = context.renderFreezeStatus({
    legal_hold_active: false,
    dispute_paused: true,
  });

  assert.match(html, /Dispute pause active/);
  assert.match(html, /funding, settlement, SME withdrawal, and investor payout claims/);
  assert.doesNotMatch(html, /Legal hold active/);
});

test('renders both active freeze types and rejects incomplete backend status', () => {
  const html = context.renderFreezeStatus({
    legal_hold_active: true,
    dispute_paused: true,
  });

  assert.match(html, /Legal hold active/);
  assert.match(html, /Dispute pause active/);
  assert.throws(
    () => context.renderFreezeStatus({ legal_hold_active: false }),
    /invalid escrow freeze status/,
  );
});

test('loads freeze state from the backend and renders the dispute pause', async () => {
  const elements = {
    status: { innerHTML: '' },
    'freeze-status': { innerHTML: '', textContent: '' },
  };
  const requests = [];
  context.document = {
    getElementById: (id) => elements[id],
  };
  context.fetch = async (url) => {
    requests.push(url);
    return {
      ok: true,
      status: 200,
      json: async () => url.endsWith('/api/escrow-status')
        ? { legal_hold_active: false, dispute_paused: true }
        : { status: 'ok', service: 'backend', contracts: ['escrow'] },
    };
  };

  await context.loadStatus();

  assert.ok(requests.some((url) => url.endsWith('/api/escrow-status')));
  assert.match(elements['freeze-status'].innerHTML, /Dispute pause active/);
  assert.match(elements['freeze-status'].innerHTML, /investor payout claims/);
});

test('renders funding progress from escrow state', () => {
  assert.equal(typeof context.renderFundingProgress, 'function');
  const html = context.renderFundingProgress({
    funded_amount: 250,
    target_amount: 1000,
  });

  assert.match(html, /25%/);
  assert.match(html, /250/);
  assert.match(html, /1000/);
});

test('runs the claim flow with the mock wallet', async () => {
  assert.equal(typeof context.runMockWalletClaim, 'function');
  const calls = [];
  context.fetch = async (url, options = {}) => {
    calls.push({ url, options });
    return {
      ok: true,
      status: 200,
      json: async () => ({ status: 'claimed', tx_hash: '0xabc' }),
    };
  };

  const result = await context.runMockWalletClaim('escrow-1', 'investor-1');

  assert.equal(result.status, 'claimed');
  assert.ok(calls.some(({ url }) => url.includes('/api/claims')));
  assert.ok(calls.some(({ options }) => options.method === 'POST'));
});
