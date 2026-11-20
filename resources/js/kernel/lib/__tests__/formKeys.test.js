// node --test — form/dialog key semantics.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
    commitOnEnter,
    composerKeydown,
    isCommandEnter,
    isComposing,
    isEditableTarget,
    isEnterSubmit,
    isMultilineTarget,
} from '../formKeys.js';

// Minimal fake KeyboardEvent; only the sorting logic is under test
function ev(overrides = {}) {
    let prevented = false;
    return {
        key: 'Enter',
        shiftKey: false,
        metaKey: false,
        ctrlKey: false,
        altKey: false,
        isComposing: false,
        keyCode: 13,
        preventDefault() {
            prevented = true;
        },
        get defaultPrevented() {
            return prevented;
        },
        ...overrides,
    };
}

test('plain Enter submits; Shift+Enter does not', () => {
    assert.ok(isEnterSubmit(ev()));
    assert.ok(!isEnterSubmit(ev({ shiftKey: true })));
    assert.ok(!isEnterSubmit(ev({ key: 'a' })));
    assert.ok(!isEnterSubmit(ev({ key: 'Escape' })));
});

test('Enter with a modifier is not plain submit (that is the Cmd/Ctrl+Enter path)', () => {
    assert.ok(!isEnterSubmit(ev({ metaKey: true })));
    assert.ok(!isEnterSubmit(ev({ ctrlKey: true })));
    assert.ok(!isEnterSubmit(ev({ altKey: true })));
});

test('Cmd+Enter (macOS) and Ctrl+Enter (Windows/Linux) are both recognized', () => {
    assert.ok(isCommandEnter(ev({ metaKey: true })));
    assert.ok(isCommandEnter(ev({ ctrlKey: true })));
    // Plain Enter is not command-enter, otherwise textareas lose newline
    assert.ok(!isCommandEnter(ev()));
    assert.ok(!isCommandEnter(ev({ metaKey: true, key: 's' })));
});

test('IME: Enter while composing never submits', () => {
    // Two sentinels seen in the field
    assert.ok(isComposing(ev({ isComposing: true })));
    assert.ok(isComposing(ev({ keyCode: 229 })));

    assert.ok(!isEnterSubmit(ev({ isComposing: true })));
    assert.ok(!isEnterSubmit(ev({ keyCode: 229 })));
    assert.ok(!isCommandEnter(ev({ metaKey: true, isComposing: true })));
});

// --- target sorting ------------------------------------------------------

/** Minimal Element stub whose `closest()` walks the parent chain and matches selectors exactly. */
class FakeElement {
    constructor(tag, { contenteditable = null, parent = null } = {}) {
        this.tag = tag;
        this.contenteditable = contenteditable;
        this.parent = parent;
    }

    #matches(selector) {
        return selector.split(',').some((raw) => {
            const s = raw.trim();
            if (s === this.tag) return true;
            if (s === '[contenteditable=""]') return this.contenteditable === '';
            if (s === '[contenteditable="true"]') return this.contenteditable === 'true';
            return false;
        });
    }

    closest(selector) {
        let node = this;
        while (node) {
            if (node.#matches(selector)) return node;
            node = node.parent;
        }
        return null;
    }
}

const el = (tag, opts) => new FakeElement(tag, opts);

test('multiline targets (textarea/contenteditable) are recognized apart from input', () => {
    globalThis.Element = FakeElement;
    try {
        assert.ok(isMultilineTarget(ev({ target: el('textarea') })));
        assert.ok(isMultilineTarget(ev({ target: el('div', { contenteditable: 'true' }) })));
        assert.ok(isMultilineTarget(ev({ target: el('div', { contenteditable: '' }) })));

        assert.ok(!isMultilineTarget(ev({ target: el('input') })));
        assert.ok(!isMultilineTarget(ev({ target: null })));
        // contenteditable="false" is NOT editable
        assert.ok(!isMultilineTarget(ev({ target: el('div', { contenteditable: 'false' }) })));

        // isEditableTarget is broader: input and select count too
        assert.ok(isEditableTarget(ev({ target: el('input') })));
        assert.ok(isEditableTarget(ev({ target: el('select') })));
        assert.ok(!isEditableTarget(ev({ target: el('button') })));
    } finally {
        delete globalThis.Element;
    }
});

test('nested targets: the ancestor is inspected, not the target tag itself', () => {
    globalThis.Element = FakeElement;
    try {
        // <span> inside [contenteditable]
        const editor = el('div', { contenteditable: 'true' });
        const span = el('span', { parent: editor });
        assert.ok(isMultilineTarget(ev({ target: span })));
        assert.ok(isEditableTarget(ev({ target: span })));

        // <span> inside a plain <div>: no editable ancestor
        const polos = el('span', { parent: el('div') });
        assert.ok(!isMultilineTarget(ev({ target: polos })));
        assert.ok(!isEditableTarget(ev({ target: polos })));

        // A button inside a dialog form is not an editable target
        const tombol = el('button', { parent: el('form') });
        assert.ok(!isEditableTarget(ev({ target: tombol })));
    } finally {
        delete globalThis.Element;
    }
});

// --- chat composer --------------------------------------------------------

test('composer: Enter sends (and holds the newline), Shift+Enter passes through to the textarea', () => {
    const terkirim = [];
    const handle = composerKeydown({ send: () => terkirim.push('kirim') });

    const enter = ev();
    handle(enter);
    assert.deepEqual(terkirim, ['kirim']);
    assert.ok(enter.defaultPrevented, 'Enter wajib preventDefault, kalau tidak newline ikut masuk');

    const shift = ev({ shiftKey: true });
    handle(shift);
    assert.deepEqual(terkirim, ['kirim'], 'Shift+Enter tidak boleh mengirim');
    assert.ok(!shift.defaultPrevented, 'Shift+Enter wajib lolos supaya jadi newline');
});

test('composer: Cmd/Ctrl+Enter also sends, IME does not', () => {
    const terkirim = [];
    const handle = composerKeydown({ send: () => terkirim.push('kirim') });

    handle(ev({ metaKey: true }));
    handle(ev({ ctrlKey: true }));
    assert.equal(terkirim.length, 2);

    handle(ev({ isComposing: true }));
    handle(ev({ keyCode: 229 }));
    assert.equal(terkirim.length, 2, 'Enter saat komposisi IME = memilih kandidat kata, bukan mengirim');
});

test('composer: `before` may claim Enter (mention / slash-command menu)', () => {
    const terkirim = [];
    const handle = composerKeydown({
        send: () => terkirim.push('kirim'),
        before: (e) => e.key === 'Enter' && e.menuTerbuka === true,
    });

    handle(ev({ menuTerbuka: true }));
    assert.deepEqual(terkirim, [], 'menu yang terbuka memakai Enter untuk memilih item');

    handle(ev({ menuTerbuka: false }));
    assert.deepEqual(terkirim, ['kirim']);
});

// --- commit on blur -------------------------------------------------------

test('commitOnEnter: Enter blurs and blocks implicit submission of the parent form', () => {
    let terblur = 0;
    const target = { blur: () => (terblur += 1) };

    const enter = ev({ target });
    assert.equal(commitOnEnter(enter), true);
    assert.equal(terblur, 1);
    assert.ok(enter.defaultPrevented, 'tanpa preventDefault, form di sekelilingnya ikut ter-submit');

    const shift = ev({ target, shiftKey: true });
    assert.equal(commitOnEnter(shift), false);
    assert.equal(terblur, 1);
});
