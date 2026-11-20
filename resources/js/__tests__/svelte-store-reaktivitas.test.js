// Runner: `node --test`.
// Bug-class guard, not a unit test: legacy-mode Svelte components (`export let`/`$:`) that read runes stores via CONTEXT/IMPORT don't re-render when the store changes.
// Based on compiled output: `$.untrack(() => handle.x)` freezes bare store handles, and `$.legacy_pre_effect(deps, body)` (a `$:` block) whose body touches a handle missing from deps.
// Plain handles (`admin.x`) are flagged; prop accessors (`admin().x`) are safe since the compiler adds `$.deep_read_state(handle())`.
// If red: move the component to runes mode (`$props()`/`$derived`/`$effect`), using `untrack` for effects that call read-write state functions to avoid loops.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { compile } from 'svelte/compiler';

const JS_ROOT = path.resolve(fileURLToPath(new URL('.', import.meta.url)), '..');
const HANDLE = 'chat|view|admin|reseller|ui|store|hub|market|dwebenv';
// Plain handles only: `admin().x` (prop) is safe because of deep_read_state.
const TMPL_BEKU = new RegExp(String.raw`\$\.untrack\(\(\) => (${HANDLE})\.([a-zA-Z_]+)`, 'g');
const PAKAI_HANDLE = new RegExp(String.raw`\b(${HANDLE})\.[a-zA-Z_]+`, 'g');
// Legitimate exceptions are marked in source: `// svelte-legacy-store-ok: <reason>`
const IZIN = /svelte-legacy-store-ok:/;

function daftarSvelte(dir, out = []) {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) daftarSvelte(p, out);
        else if (e.name.endsWith('.svelte')) out.push(p);
    }
    return out;
}

/** (deps, body) pair of each `$.legacy_pre_effect(...)`, cut by parenthesis counting. */
function preEffects(code) {
    const out = [];
    const TANDA = '$.legacy_pre_effect(';
    let i = 0;
    while ((i = code.indexOf(TANDA, i)) !== -1) {
        let depth = 0;
        let j = i + TANDA.length - 1;
        for (; j < code.length; j++) {
            if (code[j] === '(') depth++;
            else if (code[j] === ')' && --depth === 0) break;
        }
        const args = code.slice(i + TANDA.length, j);
        const potong = args.indexOf(', () => ');
        if (potong !== -1) out.push([args.slice(0, potong), args.slice(potong)]);
        i = j;
    }
    return out;
}

// Only components that can hold a store need compiling; presentational ones can't be hit and compiling is expensive.
const SUMBER_STORE = /\buse[A-Z]\w*\(|from '[^']*\.svelte\.js'/;

function periksa(file) {
    const src = fs.readFileSync(file, 'utf8');
    if (IZIN.test(src) || !SUMBER_STORE.test(src)) return [];
    let code;
    try {
        code = compile(src, { generate: 'client', filename: file }).js.code;
    } catch {
        return []; // compile failures are not this guard's concern; the build catches them
    }

    const temuan = new Set();
    for (const m of code.matchAll(TMPL_BEKU)) temuan.add(`template beku: ${m[1]}.${m[2]}`);
    for (const [deps, body] of preEffects(code)) {
        for (const m of body.matchAll(PAKAI_HANDLE)) {
            const polos = !body.includes(`${m[1]}()`); // `admin().x` = prop, safe
            if (polos && !deps.includes(m[1])) temuan.add(`$: beku: ${m[0]}`);
        }
    }
    return [...temuan];
}

test('no legacy-mode component reads a runes store in a frozen way', () => {
    const rusak = [];
    for (const f of daftarSvelte(JS_ROOT)) {
        const temuan = periksa(f);
        if (temuan.length) rusak.push(`${path.relative(JS_ROOT, f)}\n      ${temuan.join('\n      ')}`);
    }
    assert.deepEqual(
        rusak,
        [],
        'These components read runes stores untracked (move them to runes mode, '
            + 'or add the comment `// svelte-legacy-store-ok: <reason>` if intentional):\n  '
            + rusak.join('\n  '),
    );
});
