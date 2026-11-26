// node --test — message search shared by the sidebar and the thread.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { matchMessage, searchConversations, snippetAround } from '../search.js';

const ID = 'ab'.repeat(32);
const decode = (s) => s.replace(`@[${ID}]`, '@Ani');

test('text matches case-insensitively', () => {
    assert.equal(matchMessage({ text: 'Halo Dunia' }, ' dunia '), true);
    assert.equal(matchMessage({ text: 'Halo' }, 'dunia'), false);
    assert.equal(matchMessage({ text: 'Halo' }, '  '), false);
});

test('file names match, generated voice file names do not', () => {
    assert.equal(matchMessage({ file: { name: 'Laporan.pdf' } }, 'laporan'), true);
    assert.equal(matchMessage({ file: { name: 'dchat-voice-1.webm', voice: true } }, 'dchat'), false);
});

test('system, deleted, locked, invite and card messages never match', () => {
    for (const k of ['sys', 'deleted', 'locked', 'invite', 'card']) {
        assert.equal(matchMessage({ text: 'kata', [k]: {} }, 'kata'), false);
    }
});

test('a mention matches by name, not by the raw id', () => {
    const m = { text: `hai @[${ID}]` };
    assert.equal(matchMessage(m, 'ani', decode), true);
    assert.equal(matchMessage(m, 'abab', decode), false);
});

test('snippet keeps the match and marks the cut sides', () => {
    const s = snippetAround('x'.repeat(50) + ' kata ' + 'y'.repeat(50), 'KATA', 5);
    assert.match(s, /^….*kata.*…$/);
    assert.equal(snippetAround('baris\nsatu', 'satu'), 'baris satu');
});

test('results span conversations, newest first, capped, from two characters', () => {
    const msgs = {
        a: [{ text: 'kata 1', sent_at: 1 }, { text: 'kata 3', sent_at: 3 }],
        b: [{ text: 'kata 2', sent_at: 2 }],
    };
    const convs = [{ topic: 'a' }, { topic: 'b' }, { topic: 'not-loaded' }];
    const run = (q, n) => searchConversations(convs, (topic) => msgs[topic], q, undefined, n);
    assert.deepEqual(run('kata').hits.map((h) => h.m.text), ['kata 3', 'kata 2', 'kata 1']);
    assert.equal(run('kata').capped, false);
    assert.equal(run('kata', 2).hits.length, 2);
    assert.equal(run('kata', 2).capped, true);
    assert.deepEqual(run('k'), { hits: [], capped: false });
});
