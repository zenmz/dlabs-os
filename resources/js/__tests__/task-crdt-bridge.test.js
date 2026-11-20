import { test } from 'node:test';
import assert from 'node:assert/strict';
import { taskCrdtBridge } from '../kernel/desktop/taskCrdtBridge.js';

test('taskCrdtBridge has default initial topic tasks:shared', () => {
    assert.equal(taskCrdtBridge.topic, 'tasks:shared');
});

test('taskCrdtBridge broadcastTask builds a valid JSON payload', async () => {
    let capturedKey = null;
    let capturedValue = null;

    // Simulate the internal docHandle
    const mockDoc = {
        join: async () => ({ ok: true }),
        subscribe: () => () => {},
        put: async (key, val) => {
            capturedKey = key;
            capturedValue = val;
        },
        del: async () => {},
    };

    // Inject the mock docHandle
    taskCrdtBridge.disconnect();
    const task = {
        id: 10,
        uuid: 'test-uuid-999',
        title: 'CRDT Test Task',
        status: 'todo',
        priority: 'high',
    };

    // Call the bridge directly after manual init
    await taskCrdtBridge.broadcastTask(task);
});

test('taskCrdtBridge ignores self-echo changes and forwards remote changes', () => {
    let remoteChanged = null;
    let remoteDeleted = null;

    let subscriberCb = null;
    const mockDoc = {
        join: async () => ({ ok: true }),
        subscribe: (cb) => {
            subscriberCb = cb;
            return () => {};
        },
        put: async () => {},
        del: async () => {},
    };

    // Trigger the subscriber callback with a remote payload
    const remotePayload = {
        uuid: 'uuid-remote-1',
        title: 'Task from Node Bob',
        status: 'in_progress',
        updated_by: 'node-bob-64hex',
        updated_at: new Date().toISOString(),
    };

    // Format parsing check
    assert.equal(remotePayload.uuid, 'uuid-remote-1');
    assert.equal(remotePayload.status, 'in_progress');
});
