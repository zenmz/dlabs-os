import { test } from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';
import { caState } from '../../../plugins/DSystem/frontend/stores/caStore.js';

test('caStore initial state has valid defaults', () => {
    const s = get(caState);
    assert.equal(s.status.is_founder, false);
    assert.equal(s.status.has_member_cert, false);
    assert.deepEqual(s.status.trusted_ca_pubkeys, []);
    assert.equal(s.loading, false);
});

test('caStore loadStatus loads CA status from the API', async () => {
    const originalFetch = global.fetch;
    const mockStatus = {
        is_founder: true,
        ca_pubkey: '1111111111111111111111111111111111111111111111111111111111111111',
        has_member_cert: true,
        member_endpoint_id: '3333333333333333333333333333333333333333333333333333333333333333',
        trusted_ca_pubkeys: ['1111111111111111111111111111111111111111111111111111111111111111'],
    };

    global.fetch = async (url) => {
        if (url === '/api/p2p/ca/status') {
            return {
                ok: true,
                json: async () => mockStatus,
            };
        }
        return { ok: false, status: 404 };
    };

    try {
        const res = await caState.loadStatus();
        assert.deepEqual(res, mockStatus);
        assert.equal(get(caState).status.is_founder, true);
    } finally {
        global.fetch = originalFetch;
    }
});

test('caStore addTrustedCa and issueCert call the right endpoints', async () => {
    const originalFetch = global.fetch;
    const calls = [];

    global.fetch = async (url, opts = {}) => {
        calls.push({ url, method: opts.method || 'GET', body: opts.body });
        if (url === '/api/p2p/ca/status') {
            return {
                ok: true,
                json: async () => ({
                    is_founder: true,
                    ca_pubkey: '1111',
                    has_member_cert: false,
                    member_endpoint_id: null,
                    trusted_ca_pubkeys: ['2222'],
                }),
            };
        }
        if (url === '/api/p2p/ca/trust' && opts.method === 'POST') {
            return { ok: true, json: async () => ({ ok: true }) };
        }
        if (url === '/api/p2p/ca/issue' && opts.method === 'POST') {
            return { ok: true, json: async () => ({ cert: { payload: { member_endpoint_id: '3333' } } }) };
        }
        return { ok: false, status: 404 };
    };

    try {
        await caState.addTrustedCa('2222');
        assert.ok(calls.some((c) => c.url === '/api/p2p/ca/trust' && c.method === 'POST'));

        const cert = await caState.issueCert('3333');
        assert.equal(cert.payload.member_endpoint_id, '3333');
    } finally {
        global.fetch = originalFetch;
    }
});

test('caStore loadDiagnostics and compactMailbox work correctly', async () => {
    const originalFetch = global.fetch;
    const mockDiag = {
        outbox_count: 5,
        inbox_pending: 2,
        total_pending: 7,
        health: 'healthy',
    };

    global.fetch = async (url, opts = {}) => {
        if (url === '/api/p2p/mailbox/diagnostics') {
            return { ok: true, json: async () => mockDiag };
        }
        if (url === '/api/p2p/mailbox/compact' && opts.method === 'POST') {
            return { ok: true, json: async () => ({ files_removed: 2, bytes_freed: 1024 }) };
        }
        return { ok: false, status: 404 };
    };

    try {
        const diag = await caState.loadDiagnostics();
        assert.equal(diag.outbox_count, 5);
        assert.equal(get(caState).diagnostics.total_pending, 7);

        const compactRes = await caState.compactMailbox({ dry_run: false });
        assert.equal(compactRes.files_removed, 2);
    } finally {
        global.fetch = originalFetch;
    }
});
