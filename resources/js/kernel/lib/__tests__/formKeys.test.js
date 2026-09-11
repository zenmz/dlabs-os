// node --test — semantik tombol form/dialog.
//
// Berkas ini satu-satunya penjaga aturan "Enter itu apa" untuk shell dialog
// kernel DAN empat composer chat. Semua pemanggilnya `.svelte`, yang tak
// tersentuh harness ini — jadi kalau aturan di sini longgar, tak ada jaring
// lain di bawahnya. Itu persis kenapa versi ad-hoc sebelumnya bisa berbeda
// empat cara tanpa ada yang sadar.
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

// KeyboardEvent palsu seminimal mungkin — yang diuji murni logika pemilahan,
// bukan DOM. `target` diisi hanya oleh tes yang memang memeriksanya.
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

test('Enter polos = submit; Shift+Enter tidak', () => {
    assert.ok(isEnterSubmit(ev()));
    assert.ok(!isEnterSubmit(ev({ shiftKey: true })));
    assert.ok(!isEnterSubmit(ev({ key: 'a' })));
    assert.ok(!isEnterSubmit(ev({ key: 'Escape' })));
});

test('Enter dengan modifier bukan submit polos — itu jalur Cmd/Ctrl+Enter', () => {
    assert.ok(!isEnterSubmit(ev({ metaKey: true })));
    assert.ok(!isEnterSubmit(ev({ ctrlKey: true })));
    assert.ok(!isEnterSubmit(ev({ altKey: true })));
});

test('Cmd+Enter (macOS) dan Ctrl+Enter (Windows/Linux) sama-sama dikenali', () => {
    assert.ok(isCommandEnter(ev({ metaKey: true })));
    assert.ok(isCommandEnter(ev({ ctrlKey: true })));
    // Enter polos bukan command-enter — kalau ini bocor, textarea kehilangan newline.
    assert.ok(!isCommandEnter(ev()));
    assert.ok(!isCommandEnter(ev({ metaKey: true, key: 's' })));
});

test('IME: Enter saat menyusun kata TIDAK pernah men-submit', () => {
    // Dua sentinel yang keduanya muncul di lapangan.
    assert.ok(isComposing(ev({ isComposing: true })));
    assert.ok(isComposing(ev({ keyCode: 229 })));

    assert.ok(!isEnterSubmit(ev({ isComposing: true })));
    assert.ok(!isEnterSubmit(ev({ keyCode: 229 })));
    assert.ok(!isCommandEnter(ev({ metaKey: true, isComposing: true })));
});

// --- pemilahan target ------------------------------------------------------

/**
 * Stub Element seminimal mungkin TAPI dengan `closest()` yang benar-benar
 * menelusuri rantai parent dan mencocokkan selector secara EKSAK.
 *
 * Versi sebelumnya memakai `selector.includes(this.tag)`, yang lulus untuk
 * selector salah ketik ('inputx' mengandung 'input') dan menganggap
 * `contenteditable="false"` sebagai editable. Yang justru jadi alasan memakai
 * `closest()` — target bersarang, mis. `<span>` di dalam `[contenteditable]`
 * atau elemen di dalam textarea — malah tak teruji sama sekali.
 */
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

test('target multiline (textarea/contenteditable) dikenali terpisah dari input', () => {
    globalThis.Element = FakeElement;
    try {
        assert.ok(isMultilineTarget(ev({ target: el('textarea') })));
        assert.ok(isMultilineTarget(ev({ target: el('div', { contenteditable: 'true' }) })));
        assert.ok(isMultilineTarget(ev({ target: el('div', { contenteditable: '' }) })));

        assert.ok(!isMultilineTarget(ev({ target: el('input') })));
        assert.ok(!isMultilineTarget(ev({ target: null })));
        // contenteditable="false" BUKAN editable — ini yang lolos di stub lama.
        assert.ok(!isMultilineTarget(ev({ target: el('div', { contenteditable: 'false' }) })));

        // isEditableTarget lebih luas: input & select ikut terhitung.
        assert.ok(isEditableTarget(ev({ target: el('input') })));
        assert.ok(isEditableTarget(ev({ target: el('select') })));
        assert.ok(!isEditableTarget(ev({ target: el('button') })));
    } finally {
        delete globalThis.Element;
    }
});

test('target bersarang: yang dilihat adalah leluhurnya, bukan tag target itu sendiri', () => {
    globalThis.Element = FakeElement;
    try {
        // <span> di dalam [contenteditable] — inilah alasan memakai closest().
        const editor = el('div', { contenteditable: 'true' });
        const span = el('span', { parent: editor });
        assert.ok(isMultilineTarget(ev({ target: span })));
        assert.ok(isEditableTarget(ev({ target: span })));

        // <span> di dalam <div> biasa: tak ada leluhur yang editable.
        const polos = el('span', { parent: el('div') });
        assert.ok(!isMultilineTarget(ev({ target: polos })));
        assert.ok(!isEditableTarget(ev({ target: polos })));

        // Tombol DI DALAM form dialog tetap bukan target editable — kalau ini
        // salah, Enter di tombol akan diperlakukan sebagai ketikan.
        const tombol = el('button', { parent: el('form') });
        assert.ok(!isEditableTarget(ev({ target: tombol })));
    } finally {
        delete globalThis.Element;
    }
});

// --- composer chat ---------------------------------------------------------

test('composer: Enter kirim (dan menahan newline), Shift+Enter lolos ke textarea', () => {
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

test('composer: Cmd/Ctrl+Enter juga mengirim, IME tidak', () => {
    const terkirim = [];
    const handle = composerKeydown({ send: () => terkirim.push('kirim') });

    handle(ev({ metaKey: true }));
    handle(ev({ ctrlKey: true }));
    assert.equal(terkirim.length, 2);

    handle(ev({ isComposing: true }));
    handle(ev({ keyCode: 229 }));
    assert.equal(terkirim.length, 2, 'Enter saat komposisi IME = memilih kandidat kata, bukan mengirim');
});

test('composer: `before` boleh mengklaim Enter (menu mention / slash-command)', () => {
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

// --- commit on blur --------------------------------------------------------

test('commitOnEnter: Enter mem-blur dan menahan implicit submission form induk', () => {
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
