import { test } from 'node:test';
import assert from 'node:assert/strict';
import { findSystemPackage } from '../systemOperation.js';

test('findSystemPackage picks the protected plugin declaring the system-settings role', () => {
    const picked = findSystemPackage([
        { slug: 'notify', category: 'system', protected: true },
        { slug: 'dsystem', category: 'system', protected: true, role: 'system-settings' },
    ]);
    assert.equal(picked?.slug, 'dsystem');
    assert.equal(findSystemPackage([{ slug: 'notify', category: 'system', protected: true }]), null);
    assert.equal(findSystemPackage(null), null);
});

test('findSystemPackage requires protected === true', () => {
    assert.equal(findSystemPackage([{ slug: 'rogue', role: 'system-settings' }]), null);
});

test('findSystemPackage picks the lowest slug when two protected plugins declare the role', () => {
    const mk = (slug) => ({ slug, protected: true, role: 'system-settings' });
    assert.equal(findSystemPackage([mk('zeta'), mk('alpha')])?.slug, 'alpha');
});
