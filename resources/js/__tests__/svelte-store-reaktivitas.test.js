// Runner: `node --test` (bawaan, nol dependency).
//
// PENJAGA KELAS BUG, bukan uji unit biasa. Komponen Svelte legacy-mode (`export let`/`$:`)
// yang membaca store runes lewat CONTEXT/IMPORT tidak ikut render ulang saat store berubah —
// kodenya benar, state-nya benar, hanya layarnya yang tak pernah menyusul. Itu lolos
// berbulan-bulan di DChat (lihat plugins/DChat/docs/20260807-*).
//
// Dasarnya kode HASIL KOMPILASI, bukan tebak-tebakan regex atas source:
//   1. `$.untrack(() => handle.x)` — compiler SENGAJA meng-untrack ekspresi template yang
//      menyentuh state lokal. Kalau isinya handle store, nilainya beku.
//   2. `$.legacy_pre_effect(deps, body)` (= blok `$:`) yang body-nya menyentuh handle store
//      sementara deps-nya tidak.
// Handle yang datang sebagai PROP aman: compiler mengiringinya `$.deep_read_state(handle())`
// yang berlangganan ke isi store — makanya pembeda di sini adalah handle POLOS (`admin.x`)
// vs pengakses prop (`admin().x`).
//
// Kalau test ini merah: pindahkan komponennya ke runes mode (`$props()`/`$derived`/`$effect`).
// Ingat `untrack` untuk efek yang MEMANGGIL fungsi baca-tulis state yang sama, kalau tidak
// efeknya melacak tulisannya sendiri → loop.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { compile } from 'svelte/compiler';

const JS_ROOT = path.resolve(fileURLToPath(new URL('.', import.meta.url)), '..');
const HANDLE = 'chat|view|admin|reseller|ui|store|hub|market|dwebenv';
// Handle POLOS saja: `admin().x` (prop) aman karena diiringi deep_read_state.
const TMPL_BEKU = new RegExp(String.raw`\$\.untrack\(\(\) => (${HANDLE})\.([a-zA-Z_]+)`, 'g');
const PAKAI_HANDLE = new RegExp(String.raw`\b(${HANDLE})\.[a-zA-Z_]+`, 'g');
// Pengecualian sah ditandai di source: `// svelte-legacy-store-ok: <alasan>`
const IZIN = /svelte-legacy-store-ok:/;

function daftarSvelte(dir, out = []) {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) daftarSvelte(p, out);
        else if (e.name.endsWith('.svelte')) out.push(p);
    }
    return out;
}

/** Pasangan (deps, body) tiap `$.legacy_pre_effect(...)`, dipotong dgn hitung kurung. */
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

// Hanya komponen yang benar-benar bisa memegang store yang perlu dikompilasi — sisanya
// (komponen presentasional) tak mungkin kena, dan kompilasinya mahal.
const SUMBER_STORE = /\buse[A-Z]\w*\(|from '[^']*\.svelte\.js'/;

function periksa(file) {
    const src = fs.readFileSync(file, 'utf8');
    if (IZIN.test(src) || !SUMBER_STORE.test(src)) return [];
    let code;
    try {
        code = compile(src, { generate: 'client', filename: file }).js.code;
    } catch {
        return []; // kegagalan kompilasi bukan urusan penjaga ini — build yang menangkapnya
    }

    const temuan = new Set();
    for (const m of code.matchAll(TMPL_BEKU)) temuan.add(`template beku: ${m[1]}.${m[2]}`);
    for (const [deps, body] of preEffects(code)) {
        for (const m of body.matchAll(PAKAI_HANDLE)) {
            const polos = !body.includes(`${m[1]}()`); // `admin().x` = prop, aman
            if (polos && !deps.includes(m[1])) temuan.add(`$: beku: ${m[0]}`);
        }
    }
    return [...temuan];
}

test('tak ada komponen legacy-mode yang membaca store runes secara beku', () => {
    const rusak = [];
    for (const f of daftarSvelte(JS_ROOT)) {
        const temuan = periksa(f);
        if (temuan.length) rusak.push(`${path.relative(JS_ROOT, f)}\n      ${temuan.join('\n      ')}`);
    }
    assert.deepEqual(
        rusak,
        [],
        'Komponen berikut membaca store runes tanpa terlacak (pindahkan ke runes mode, '
            + 'atau beri komentar `// svelte-legacy-store-ok: <alasan>` kalau memang disengaja):\n  '
            + rusak.join('\n  '),
    );
});
