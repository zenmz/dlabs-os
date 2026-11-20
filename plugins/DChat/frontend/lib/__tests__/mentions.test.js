// Unit test for lib/mentions.js: mention convention @[id] ⇄ @Name (wire interop).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { encodeMentions, decodeMentions, renderMentionParts, mentionsMe } from '../mentions.js';

const ID = 'b'.repeat(64);
const ID2 = 'c'.repeat(64);
const resolve = (id) => (id === ID ? 'Budi' : id === ID2 ? 'Budi Santoso' : 'X');

test('encodeMentions: selected @Name → @[id]', () => {
    assert.equal(encodeMentions('Halo @Budi apa kabar', [{ id: ID, name: 'Budi' }]), `Halo @[${ID}] apa kabar`);
});

test('encodeMentions: longest name wins (no overwriting)', () => {
    const out = encodeMentions('@Budi Santoso vs @Budi', [
        { id: ID, name: 'Budi' },
        { id: ID2, name: 'Budi Santoso' },
    ]);
    assert.equal(out, `@[${ID2}] vs @[${ID}]`);
});

test('encodeMentions: @arbitrary without a pick = plain text', () => {
    assert.equal(encodeMentions('@random text', []), '@random text');
});

test('decodeMentions: @[id] → @Name', () => {
    assert.equal(decodeMentions(`Halo @[${ID}]`, resolve), 'Halo @Budi');
});

test('round-trip encode→decode', () => {
    const src = 'Hai @Budi';
    const encoded = encodeMentions(src, [{ id: ID, name: 'Budi' }]);
    assert.equal(decodeMentions(encoded, resolve), src);
});

test('mentionsMe: self-mention detection', () => {
    assert.equal(mentionsMe(`yo @[${ID}]`, ID), true);
    assert.equal(mentionsMe(`yo @[${ID}]`, ID2), false);
    assert.equal(mentionsMe(null, ID), false);
});

test('renderMentionParts: text/mention segmentation + me flag', () => {
    const parts = renderMentionParts(`hi @[${ID}] end`, ID);
    assert.deepEqual(parts, [
        { t: 'text', v: 'hi ' },
        { t: 'mention', id: ID, me: true },
        { t: 'text', v: ' end' },
    ]);
});

test('@semua mentions every member', () => {
    assert.equal(mentionsMe('rapat jam 3 @semua', ID), true);
    assert.equal(mentionsMe('@semua, cek ini', ID), true);
});

test('@semua inside a word is not a mention', () => {
    assert.equal(mentionsMe('email@semua.id', ID), false);
    assert.equal(mentionsMe('@semuanya', ID), false);
});

test('@semua stays plain text when sent', () => {
    assert.equal(encodeMentions('halo @semua', [{ id: 'all', name: 'semua' }]), 'halo @semua');
});

test('renderMentionParts highlights @semua together with normal mentions', () => {
    const parts = renderMentionParts(`@semua dan @[${ID}]`, ID2);
    assert.deepEqual(parts.map((p) => p.t), ['mention', 'text', 'mention']);
    assert.equal(parts[0].all, true);
    assert.equal(parts[2].id, ID);
});
