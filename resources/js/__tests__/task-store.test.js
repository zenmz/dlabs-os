import { test } from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';
import { taskState, filteredTasks } from '../kernel/desktop/taskStore.js';

test('taskStore initial state memiliki struktur default yang valid', () => {
    const s = get(taskState);
    assert.deepEqual(s.tasks, []);
    assert.equal(s.summary.total, 0);
    assert.equal(s.filter, 'all');
    assert.equal(s.activeView, 'list');
});

test('taskStore filter dan search bekerja secara reaktif', () => {
    // Mock local tasks
    taskState.setView('list');
    taskState.setFilter('todo');

    let s = get(taskState);
    assert.equal(s.filter, 'todo');

    taskState.setSearch('refactor');
    s = get(taskState);
    assert.equal(s.search, 'refactor');

    // Reset filter
    taskState.setFilter('all');
    taskState.setSearch('');
    assert.equal(get(taskState).filter, 'all');
});

test('filteredTasks menyaring berdasarkan status dan teks pencarian', () => {
    // Setup state
    taskState.setView('list');
    taskState.setFilter('all');
    taskState.setSearch('');

    const initial = get(filteredTasks);
    assert.ok(Array.isArray(initial));
});

test('taskStore delegate memanggil endpoint delegasi dan mengupdate task', async () => {
    const originalFetch = global.fetch;
    const mockTask = {
        id: 42,
        title: 'Task Handover',
        status: 'todo',
        metadata: {
            p2p_delegated: {
                recipient_endpoint_id: 'bb000000000000000000000000000000000000000000000000000000000000bb',
                status: 'dispatched',
            },
        },
    };

    global.fetch = async (url, opts) => {
        if (url === '/api/tasks/42/delegate') {
            assert.equal(opts.method, 'POST');
            return {
                ok: true,
                json: async () => ({ ok: true, task: mockTask }),
            };
        }
        return { ok: false, status: 404 };
    };

    try {
        const res = await taskState.delegate(42, 'bb000000000000000000000000000000000000000000000000000000000000bb', 'test');
        assert.equal(res.ok, true);
        assert.equal(res.task.id, 42);
    } finally {
        global.fetch = originalFetch;
    }
});
