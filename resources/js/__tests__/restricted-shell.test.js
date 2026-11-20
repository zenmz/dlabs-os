// Runner: `node --test`.
// FAIL-OPEN guard for the core gate: if the server reports `core_gate: true` but the recovery surface list is missing/broken, the gate must not lock the owner out.

import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';

import {
    isCoreGateArmed,
    isRecoverySurface,
    resetCoreGateCache,
    surfacesBlockedByCoreGate,
} from '../kernel/license/restrictedShell.js';

function mockStatus(body, { ok = true } = {}) {
    globalThis.fetch = async () => ({ ok, json: async () => body });
}

beforeEach(() => {
    resetCoreGateCache();
});

test('gate armed + full recovery list: non-recovery surfaces are gated', async () => {
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket', 'dsystem'] });

    assert.equal(await isCoreGateArmed(), true);
    assert.equal(await isRecoverySurface('dmarket'), true);
    assert.equal(await isRecoverySurface('dproject'), false);
});

test('gate off: nothing is gated even when the list exists', async () => {
    mockStatus({ core_gate: false, recovery_surfaces: ['dmarket'] });

    assert.equal(await isCoreGateArmed(), false);
});

test('recovery list missing while gate armed: do NOT gate', async () => {
    mockStatus({ core_gate: true });

    assert.equal(await isCoreGateArmed(), false, 'a gate without a recovery list would close its own way out');
});

test('server unreachable: do not gate, and do not cache the failure', async () => {
    globalThis.fetch = async () => {
        throw new Error('offline');
    };
    assert.equal(await isCoreGateArmed(), false);

    // A boot-time blip must not disable the gate until reload; the next request asks again.
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket'] });
    assert.equal(await isCoreGateArmed(), true);
});

test('non-ok response (e.g. 500): treated as unreachable', async () => {
    mockStatus(null, { ok: false });

    assert.equal(await isCoreGateArmed(), false);
    assert.equal(await isRecoverySurface('dmarket'), false);
});

// --- Desktop surfaces hidden (not swapped by the gate one by one) ---

const SLUGS = ['metrics', 'ai-chat', 'greeting'];
const coreUnlicensed = async () => false;
const coreLicensed = async () => true;

test('gate armed + unlicensed core: non-recovery surfaces are hidden', async () => {
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket', 'metrics'] });

    const blocked = await surfacesBlockedByCoreGate(SLUGS, coreUnlicensed);

    assert.equal(blocked.has('metrics'), false, 'metrics is a recovery surface and must stay visible');
    assert.equal(blocked.has('ai-chat'), true);
    assert.equal(blocked.has('greeting'), true);
});

test('licensed core: nothing hidden even when the gate is armed', async () => {
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket'] });

    const blocked = await surfacesBlockedByCoreGate(SLUGS, coreLicensed);

    assert.equal(blocked.size, 0);
});

test('gate off: nothing hidden, and the license need not be queried', async () => {
    mockStatus({ core_gate: false, recovery_surfaces: ['dmarket'] });

    let ditanya = false;
    const blocked = await surfacesBlockedByCoreGate(SLUGS, async () => {
        ditanya = true;
        return false;
    });

    assert.equal(blocked.size, 0);
    assert.equal(ditanya, false, 'gate off must not trigger a license query at all');
});

test('server silent: desktop shows in full, not empty', async () => {
    globalThis.fetch = async () => {
        throw new Error('offline');
    };

    const blocked = await surfacesBlockedByCoreGate(SLUGS, coreUnlicensed);

    assert.equal(blocked.size, 0, 'a failed query must not empty the desktop');
});
