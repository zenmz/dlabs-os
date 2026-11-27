import { test } from 'node:test';
import assert from 'node:assert/strict';
import { followTurn } from '../turnPoller.js';

const reply = (status, body) => Promise.resolve({ status, ok: status >= 200 && status < 300, json: () => Promise.resolve(body) });

test('polls until the turn is closed and survives a failed request', async () => {
    const answers = [() => Promise.reject(new Error('busy')), () => reply(200, { status: 'running' }), () => reply(200, { status: 'done', reply: 'hi' })];
    const urls = [];
    const out = await followTurn('/api/ai-chat', 's1', 't-1', { interval: 1, fetchFn: (url) => (urls.push(url), answers.shift()()) });
    assert.deepEqual(out, { status: 'done', reply: 'hi' });
    assert.equal(urls[0], '/api/ai-chat/s1/turns/t-1');
});

test('two waiters share one poll', async () => {
    let calls = 0;
    const fetchFn = () => (calls++, reply(200, { status: 'failed', message: 'x' }));
    const [a, b] = await Promise.all([followTurn('/b', 's', 't-2', { interval: 5, fetchFn }), followTurn('/b', 's', 't-2', { interval: 5, fetchFn })]);
    assert.equal(a, b);
    assert.equal(calls, 1);
});

test('an unknown turn is lost, and so is one past the deadline', async () => {
    assert.deepEqual(await followTurn('/b', 's', 't-3', { interval: 1, fetchFn: () => reply(404, {}) }), { status: 'lost' });
    assert.deepEqual(await followTurn('/b', 's', 't-4', { interval: 1, maxMs: 15, fetchFn: () => reply(200, { status: 'running' }) }), { status: 'lost' });
});
