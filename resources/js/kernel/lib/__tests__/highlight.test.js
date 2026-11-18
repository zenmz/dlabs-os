// node --test — pemecah teks untuk sorotan <mark> di ListItem.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { splitHighlight } from '../highlight.js';

const joined = (parts) => parts.map((p) => p.text).join('');
const matches = (parts) => parts.filter((p) => p.match).map((p) => p.text);

test('memecah teks tanpa kehilangan karakter dan mempertahankan huruf asli', () => {
    const parts = splitHighlight('Pasang panel Vendorindo di lantai 3', 'vendorindo');

    assert.equal(joined(parts), 'Pasang panel Vendorindo di lantai 3');
    assert.deepEqual(matches(parts), ['Vendorindo']);
});

test('semua kemunculan tersorot, termasuk di awal dan akhir', () => {
    const parts = splitHighlight('abc x abc', 'abc');

    assert.deepEqual(matches(parts), ['abc', 'abc']);
    assert.equal(parts[0].match, true);
    assert.equal(parts.at(-1).match, true);
});

test('kueri bertanda regex dianggap teks biasa', () => {
    assert.deepEqual(matches(splitHighlight('Biaya (revisi) naik', '(revisi)')), ['(revisi)']);
    assert.deepEqual(matches(splitHighlight('Tarif 50% naik', '50%')), ['50%']);
    assert.deepEqual(matches(splitHighlight('Tanpa bintang', '*')), []);
});

test('tanpa kueri teks kembali utuh sebagai satu potongan', () => {
    assert.deepEqual(splitHighlight('Apa saja', ''), [{ text: 'Apa saja', match: false }]);
    assert.deepEqual(splitHighlight('Apa saja', '   '), [{ text: 'Apa saja', match: false }]);
    assert.deepEqual(splitHighlight('Apa saja', null), [{ text: 'Apa saja', match: false }]);
    assert.deepEqual(splitHighlight(null, 'x'), [{ text: '', match: false }]);
});

test('kueri tanpa kecocokan mengembalikan teks utuh', () => {
    assert.deepEqual(splitHighlight('abc', 'zzz'), [{ text: 'abc', match: false }]);
});
