import { test } from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';
import { workflowState } from '../kernel/desktop/workflowStore.js';

test('workflowStore initial state memiliki struktur default yang valid', () => {
    const s = get(workflowState);
    assert.deepEqual(s.workflows, []);
    assert.equal(s.activeWorkflow, null);
    assert.equal(s.summary.total, 0);
    assert.equal(s.isDialogOpen, false);
});

test('workflowStore closeDialog mereset activeWorkflow dan menutup dialog', () => {
    workflowState.closeDialog();
    const s = get(workflowState);
    assert.equal(s.isDialogOpen, false);
    assert.equal(s.activeWorkflow, null);
});

test('workflowStore load memuat daftar workflow dari backend', async () => {
    const originalFetch = global.fetch;
    global.fetch = async (url) => {
        if (url === '/api/workspace/workflows') {
            return {
                ok: true,
                json: async () => ({
                    ok: true,
                    workflows: [
                        { id: 1, uuid: 'wf-123', title: 'Workflow Test', status: 'active' },
                    ],
                    summary: { total: 1, active: 1, completed: 0 },
                }),
            };
        }
        return { ok: false, status: 404 };
    };

    try {
        await workflowState.load();
        const s = get(workflowState);
        assert.equal(s.workflows.length, 1);
        assert.equal(s.workflows[0].title, 'Workflow Test');
        assert.equal(s.summary.total, 1);
    } finally {
        global.fetch = originalFetch;
    }
});

test('workflowStore openWorkflow memuat detail alur kerja dan membuka dialog', async () => {
    const originalFetch = global.fetch;
    global.fetch = async (url) => {
        if (url === '/api/workspace/workflows/wf-123') {
            return {
                ok: true,
                json: async () => ({
                    ok: true,
                    workflow: {
                        id: 1,
                        uuid: 'wf-123',
                        title: 'Workflow Detail Test',
                        status: 'active',
                        current_step_index: 0,
                        total_steps: 4,
                    },
                }),
            };
        }
        return { ok: false, status: 404 };
    };

    try {
        await workflowState.openWorkflow('wf-123');
        const s = get(workflowState);
        assert.equal(s.isDialogOpen, true);
        assert.equal(s.activeWorkflow.title, 'Workflow Detail Test');
    } finally {
        global.fetch = originalFetch;
    }
});
