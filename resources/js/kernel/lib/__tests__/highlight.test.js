// node --test — text splitter for <mark> highlighting in ListItem.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { splitHighlight } from '../highlight.js';

const joined = (parts) => parts.map((p) => p.text).join('');
const matches = (parts) => parts.filter((p) => p.match).map((p) => p.text);

test('splits text without losing characters and keeps original case', () => {
    const parts = splitHighlight('Pasang panel Vendorindo di lantai 3', 'vendorindo');

    assert.equal(joined(parts), 'Pasang panel Vendorindo di lantai 3');
    assert.deepEqual(matches(parts), ['Vendorindo']);
});

test('all occurrences are highlighted, including at start and end', () => {
    const parts = splitHighlight('abc x abc', 'abc');

    assert.deepEqual(matches(parts), ['abc', 'abc']);
    assert.equal(parts[0].match, true);
    assert.equal(parts.at(-1).match, true);
});

test('regex-like query is treated as plain text', () => {
    assert.deepEqual(matches(splitHighlight('Biaya (revisi) naik', '(revisi)')), ['(revisi)']);
    assert.deepEqual(matches(splitHighlight('Tarif 50% naik', '50%')), ['50%']);
    assert.deepEqual(matches(splitHighlight('Tanpa bintang', '*')), []);
});

test('no query returns the text whole as one piece', () => {
    assert.deepEqual(splitHighlight('Apa saja', ''), [{ text: 'Apa saja', match: false }]);
    assert.deepEqual(splitHighlight('Apa saja', '   '), [{ text: 'Apa saja', match: false }]);
    assert.deepEqual(splitHighlight('Apa saja', null), [{ text: 'Apa saja', match: false }]);
    assert.deepEqual(splitHighlight(null, 'x'), [{ text: '', match: false }]);
});

test('query without a match returns the whole text', () => {
    assert.deepEqual(splitHighlight('abc', 'zzz'), [{ text: 'abc', match: false }]);
});
