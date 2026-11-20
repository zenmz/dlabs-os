import { test } from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';
import { agentState } from '../kernel/p2p/agentStore.js';

test('agentStore initial state has defined defaults', () => {
    const s = get(agentState);
    assert.equal(s.profile, null);
    assert.deepEqual(s.peerAgents, []);
    assert.equal(s.loading, false);
});

test('agentStore loadProfile loads the profile from the API', async () => {
    const originalFetch = global.fetch;
    const mockProfile = {
        name: 'Antigravity Architect',
        role: 'architect',
        capabilities: ['code_review'],
    };

    global.fetch = async (url) => {
        if (url === '/api/p2p/agent-profile') {
            return {
                ok: true,
                json: async () => mockProfile,
            };
        }
        return { ok: false, status: 404 };
    };

    try {
        const profile = await agentState.loadProfile();
        assert.deepEqual(profile, mockProfile);
        assert.deepEqual(get(agentState).profile, mockProfile);
    } finally {
        global.fetch = originalFetch;
    }
});

test('agentStore loadPeerAgents loads the peer agent list', async () => {
    const originalFetch = global.fetch;
    const mockAgents = [
        {
            endpoint_id: 'bb000000000000000000000000000000000000000000000000000000000000bb',
            peer_name: 'Bob Peer',
            role: 'qa',
            online: true,
        },
    ];

    global.fetch = async (url) => {
        if (url === '/api/p2p/peer-agents') {
            return {
                ok: true,
                json: async () => mockAgents,
            };
        }
        return { ok: false, status: 404 };
    };

    try {
        const agents = await agentState.loadPeerAgents();
        assert.equal(agents.length, 1);
        assert.equal(agents[0].role, 'qa');
        assert.equal(get(agentState).peerAgents.length, 1);
    } finally {
        global.fetch = originalFetch;
    }
});
