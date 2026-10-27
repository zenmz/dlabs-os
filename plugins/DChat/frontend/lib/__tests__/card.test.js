// lib/card.js: the card sentinel accepts any package's kind while the ref rule stays fixed for older peers.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cardPreview, encodeCard, isPackageOffer, parseCard, PACKAGE_OFFER } from '../card.js';

const REF = 'a'.repeat(16) + ':' + 'b'.repeat(64);

test('kind of another package round-trips', () => {
    assert.deepEqual(parseCard(encodeCard({ kind: 'dspec.sign-request', ref: REF })), { kind: 'dspec.sign-request', ref: REF });
});

test('legacy package-offer kinds still parse', () => {
    for (const kind of [PACKAGE_OFFER, 'dnode.package-offer']) {
        assert.deepEqual(parseCard(encodeCard({ kind, ref: 'job-1' })), { kind, ref: 'job-1' });
        assert.ok(isPackageOffer(kind));
    }
    assert.equal(isPackageOffer('dspec.doc'), false);
});

test('malformed kind is not a card', () => {
    for (const kind of ['DSpec.doc', 'dspec', 'dspec.doc.x', 'dspec.Doc', '.doc', 'dspec.', 42, null]) {
        assert.equal(parseCard(encodeCard({ kind, ref: 'r' })), null, String(kind));
    }
});

test('ref rule is unchanged', () => {
    assert.equal(parseCard(encodeCard({ kind: 'dspec.doc', ref: 'x'.repeat(121) })), null);
    assert.equal(parseCard(encodeCard({ kind: 'dspec.doc', ref: 'a b' })), null);
    assert.equal(parseCard(encodeCard({ kind: 'dspec.doc', ref: '' })), null);
    assert.ok(parseCard(encodeCard({ kind: 'dspec.doc', ref: 'x'.repeat(120) })));
});

test('preview uses the owner label, then a generic label naming the package', () => {
    const t = (key, params) => `${key}${params ? JSON.stringify(params) : ''}`;
    const ownerOf = (kind) => kind.split('.')[0];

    assert.equal(cardPreview({ kind: 'dspec.doc' }, { labelFor: () => 'Dokumen', ownerOf, t }), 'Dokumen');
    assert.equal(cardPreview({ kind: 'dspec.doc' }, { labelFor: () => null, ownerOf, t }), 'card.generic{"slug":"dspec"}');
    assert.equal(cardPreview({ kind: 'dnode.package-offer' }, { labelFor: () => 'x', ownerOf, t }), 'offer.kind');
});

test('kind segments are bounded to 64 characters', () => {
    assert.ok(parseCard(encodeCard({ kind: 'a'.repeat(64) + '.' + 'b'.repeat(64), ref: 'r' })));
    assert.equal(parseCard(encodeCard({ kind: 'a'.repeat(200000) + '.b', ref: 'r' })), null);
    assert.equal(parseCard(encodeCard({ kind: 'a.' + 'b'.repeat(65), ref: 'r' })), null);
});
