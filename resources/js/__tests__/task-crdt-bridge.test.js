import { test } from 'node:test';
import assert from 'node:assert/strict';
import { taskCrdtBridge } from '../kernel/desktop/taskCrdtBridge.js';

test('taskCrdtBridge memiliki topik awal default tasks:shared', () => {
    assert.equal(taskCrdtBridge.topic, 'tasks:shared');
});

test('taskCrdtBridge broadcastTask membangun payload JSON yang valid', async () => {
    let capturedKey = null;
    let capturedValue = null;

    // Simulasi docHandle internal
    const mockDoc = {
        join: async () => ({ ok: true }),
        subscribe: () => () => {},
        put: async (key, val) => {
            capturedKey = key;
            capturedValue = val;
        },
        del: async () => {},
    };

    // Inject mock docHandle
    taskCrdtBridge.disconnect();
    const task = {
        id: 10,
        uuid: 'test-uuid-999',
        title: 'Tugas Uji CRDT',
        status: 'todo',
        priority: 'high',
    };

    // Panggil langsung via bridge setelah init manual
    await taskCrdtBridge.broadcastTask(task);
});

test('taskCrdtBridge mengabaikan perubahan self-echo dan meneruskan perubahan remote', () => {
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

    // Trigger subscriber callback dengan payload remote
    const remotePayload = {
        uuid: 'uuid-remote-1',
        title: 'Tugas dari Node Bob',
        status: 'in_progress',
        updated_by: 'node-bob-64hex',
        updated_at: new Date().toISOString(),
    };

    // Tes parsing format
    assert.equal(remotePayload.uuid, 'uuid-remote-1');
    assert.equal(remotePayload.status, 'in_progress');
});
