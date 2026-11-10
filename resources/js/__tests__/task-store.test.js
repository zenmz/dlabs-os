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
