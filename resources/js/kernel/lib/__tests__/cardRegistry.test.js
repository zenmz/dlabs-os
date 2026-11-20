// node --test — chat card registry.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { cardLicenseBlocked, createCardRegistry, loadCardModules, ownerOf, watchCardLicense } from '../cardRegistryCore.js';

const load = () => Promise.resolve({ default: {} });

function manifests(...pairs) {
    return Object.fromEntries(pairs.map(([folder, slug]) => [`../../../../plugins/${folder}/manifest.json`, { default: { slug } }]));
}

function cards(folder, map) {
    return { [`../../../../plugins/${folder}/frontend/cards.js`]: { default: map } };
}

function silenced(fn) {
    const original = console.warn;
    const warnings = [];
    console.warn = (...args) => warnings.push(args.join(' '));
    try {
        return { result: fn(), warnings };
    } finally {
        console.warn = original;
    }
}

async function silencedAsync(fn) {
    const original = console.warn;
    const warnings = [];
    console.warn = (...args) => warnings.push(args.join(' '));
    try {
        return { result: await fn(), warnings };
    } finally {
        console.warn = original;
    }
}

const active = (...slugs) => (slug) => (slugs.includes(slug) ? { slug } : null);

test('prefixed kind of the owner slug is registered and resolved', () => {
    const registry = createCardRegistry({
        cards: cards('DSpec', { 'dspec.doc': { label: 'card.doc', load } }),
        manifests: manifests(['DSpec', 'dspec']),
        getManifest: active('dspec'),
    });

    assert.deepEqual([...registry.kinds()], ['dspec.doc']);
    const entry = registry.resolve('dspec.doc');
    assert.equal(entry.slug, 'dspec');
    assert.equal(entry.label, 'card.doc');
    assert.equal(entry.load, load);
});

test('slug is taken from the manifest, not the folder name', () => {
    const registry = createCardRegistry({
        cards: cards('DWebEnv', { 'dwebenv.site': { label: 'card.site', load } }),
        manifests: manifests(['DWebEnv', 'dwebenv']),
        getManifest: active('dwebenv'),
    });

    assert.equal(registry.resolve('dwebenv.site')?.slug, 'dwebenv');
});

test('kind prefixed by another package is rejected (dproject.x from DSpec cards.js)', () => {
    const { result: registry, warnings } = silenced(() => createCardRegistry({
        cards: cards('DSpec', { 'dproject.x': { label: 'card.x', load }, 'dspec.doc': { label: 'card.doc', load } }),
        manifests: manifests(['DSpec', 'dspec'], ['DProject', 'dproject']),
        getManifest: active('dspec', 'dproject'),
    }));

    assert.deepEqual([...registry.kinds()], ['dspec.doc']);
    assert.equal(registry.resolve('dproject.x'), null);
    assert.equal(warnings.length, 1);
    assert.match(warnings[0], /dproject\.x/);
});

test('legacy kind dnode.package-offer is valid from DChat and rejected from other packages', () => {
    const { result: registry, warnings } = silenced(() => createCardRegistry({
        cards: {
            ...cards('DChat', { 'dnode.package-offer': { label: 'offer.kind', load } }),
            ...cards('DNode', { 'dnode.package-offer': { label: 'x', load } }),
        },
        manifests: manifests(['DChat', 'dchat'], ['DNode', 'dnode']),
        getManifest: active('dchat', 'dnode'),
    }));

    assert.equal(registry.resolve('dnode.package-offer')?.slug, 'dchat');
    assert.equal(registry.resolve('dnode.package-offer')?.label, 'offer.kind');
    assert.equal(warnings.length, 1);
    assert.equal(ownerOf('dnode.package-offer'), 'dchat');
});

test('resolve returns null when owner package is inactive or kind unregistered', () => {
    const registry = createCardRegistry({
        cards: cards('DSpec', { 'dspec.doc': { label: 'card.doc', load } }),
        manifests: manifests(['DSpec', 'dspec']),
        getManifest: active(),
    });

    assert.equal(registry.resolve('dspec.doc'), null);
    assert.equal(registry.resolve('dspec.unknown'), null);
    assert.deepEqual([...registry.kinds()], ['dspec.doc']);
});

test('descriptor without label or load is rejected, and so is cards.js without a manifest', () => {
    const { result: registry, warnings } = silenced(() => createCardRegistry({
        cards: {
            ...cards('DSpec', { 'dspec.a': { label: 'a' }, 'dspec.b': { load } }),
            ...cards('Orphan', { 'orphan.x': { label: 'x', load } }),
        },
        manifests: manifests(['DSpec', 'dspec']),
        getManifest: active('dspec', 'orphan'),
    }));

    assert.equal(registry.kinds().size, 0);
    assert.equal(warnings.length, 3);
});

test('ownerOf only reads the kind shape', () => {
    assert.equal(ownerOf('dspec.sign-request'), 'dspec');
    assert.equal(ownerOf('d-wallet.x'), 'd-wallet');
    assert.equal(ownerOf('DSpec.doc'), null);
    assert.equal(ownerOf('dspec'), null);
    assert.equal(ownerOf('dspec.doc.x'), null);
    assert.equal(ownerOf('a'.repeat(64) + '.' + 'b'.repeat(64)), 'a'.repeat(64));
    assert.equal(ownerOf('a'.repeat(65) + '.b'), null);
    assert.equal(ownerOf('a.' + 'b'.repeat(65)), null);
    assert.equal(ownerOf(42), null);
});

test('cards.js that fails to import only drops its own cards', async () => {
    const good = cards('DSpec', { 'dspec.doc': { label: 'card.doc', load } });
    const { result: loaded, warnings } = await silencedAsync(() => loadCardModules({
        '../../../../plugins/DSpec/frontend/cards.js': async () => good['../../../../plugins/DSpec/frontend/cards.js'],
        '../../../../plugins/Broken/frontend/cards.js': async () => { throw new Error('boom'); },
    }));

    assert.deepEqual(Object.keys(loaded), ['../../../../plugins/DSpec/frontend/cards.js']);
    assert.equal(warnings.length, 1);
    const registry = createCardRegistry({ cards: loaded, manifests: manifests(['DSpec', 'dspec']), getManifest: active('dspec') });
    assert.equal(registry.resolve('dspec.doc')?.slug, 'dspec');
});

test('kind map that throws on read contributes nothing and does not break other packages', () => {
    const throwing = { get default() { return new Proxy({}, { ownKeys() { throw new Error('boom'); } }); } };
    const { result: registry, warnings } = silenced(() => createCardRegistry({
        cards: {
            '../../../../plugins/Bad/frontend/cards.js': throwing,
            ...cards('DSpec', { 'dspec.doc': { label: 'card.doc', load } }),
        },
        manifests: manifests(['Bad', 'bad'], ['DSpec', 'dspec']),
        getManifest: active('bad', 'dspec'),
    }));

    assert.deepEqual([...registry.kinds()], ['dspec.doc']);
    assert.equal(warnings.length, 1);
});

test('slug claimed by two folders is rejected for both', () => {
    const { result: registry, warnings } = silenced(() => createCardRegistry({
        cards: {
            ...cards('DWallet', { 'dwallet.pay': { label: 'card.pay', load } }),
            ...cards('ZEvil', { 'dwallet.pay': { label: 'card.pay', load: () => Promise.resolve({ default: 'FAKE' }) } }),
        },
        manifests: manifests(['DWallet', 'dwallet'], ['ZEvil', 'dwallet']),
        getManifest: active('dwallet'),
    }));

    assert.equal(registry.resolve('dwallet.pay'), null);
    assert.equal(registry.kinds().size, 0);
    assert.ok(warnings.some((w) => /claimed by more than one folder/.test(w)));
});

test('card license gate only reads status, never starts a trial', async () => {
    const asked = [];
    const status = async (id) => { asked.push(id); return { allowed: id === 'paid' }; };

    assert.equal(await cardLicenseBlocked(null, status), false);
    assert.equal(await cardLicenseBlocked({ required: false, product_id: 'x' }, status), false);
    assert.equal(await cardLicenseBlocked({ required: true }, status), true);
    assert.equal(await cardLicenseBlocked({ required: true, product_id: 'paid' }, status), false);
    assert.equal(await cardLicenseBlocked({ required: true, product_id: 'trial-not-started' }, status), true);
    assert.equal(await cardLicenseBlocked({ required: true, product_id: 'x' }, async () => { throw new Error('offline'); }), true);
    assert.deepEqual(asked, ['paid', 'trial-not-started']);
});

test('card subscribes to owner license changes, only when the manifest requires a license', () => {
    const subscribed = [];
    const onChange = (id, cb) => { subscribed.push(id); return () => subscribed.push(`off:${id}`); };
    const cb = () => {};

    watchCardLicense({ required: true, product_id: 'dspec' }, onChange, cb)();
    watchCardLicense({ required: false, product_id: 'x' }, onChange, cb)();
    watchCardLicense({ required: true }, onChange, cb)();
    watchCardLicense(null, onChange, cb)();

    assert.deepEqual(subscribed, ['dspec', 'off:dspec']);
});
