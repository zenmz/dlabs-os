// Runner: `node --test` (bawaan, nol dependency).
//
// PENJAGA FAIL-OPEN gerbang core. Gerbang ini satu-satunya mekanisme di repo
// yang bisa mengunci pemiliknya sendiri dari desktopnya, jadi sifat "kalau
// ragu, jangan menggerbang" bukan detail implementasi — itu kontraknya.
//
// Sejak daftar permukaan pemulihan pindah ke server (config/licensing.php →
// /api/licenses/status), ada mode gagal BARU yang tak ada sebelumnya: server
// menjawab `core_gate: true` tapi daftar permukaan pemulihannya hilang/rusak.
// Kalau itu diperlakukan sebagai "gerbang menyala, tak ada permukaan
// pemulihan", desktop menutup SEMUANYA termasuk jalan keluarnya — dan
// satu-satunya pemulihan tinggal mengedit database dari terminal.

import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';

import {
    isCoreGateArmed,
    isRecoverySurface,
    resetCoreGateCache,
    surfacesBlockedByCoreGate,
} from '../kernel/license/restrictedShell.js';

function mockStatus(body, { ok = true } = {}) {
    globalThis.fetch = async () => ({ ok, json: async () => body });
}

beforeEach(() => {
    resetCoreGateCache();
});

test('gerbang menyala + daftar pemulihan lengkap: permukaan non-pemulihan tergerbang', async () => {
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket', 'dsystem'] });

    assert.equal(await isCoreGateArmed(), true);
    assert.equal(await isRecoverySurface('dmarket'), true);
    assert.equal(await isRecoverySurface('dproject'), false);
});

test('gerbang mati: tak ada yang tergerbang walau daftar ada', async () => {
    mockStatus({ core_gate: false, recovery_surfaces: ['dmarket'] });

    assert.equal(await isCoreGateArmed(), false);
});

test('daftar pemulihan hilang padahal gerbang menyala: JANGAN menggerbang', async () => {
    mockStatus({ core_gate: true });

    assert.equal(await isCoreGateArmed(), false, 'gerbang tanpa daftar pemulihan akan menutup jalan keluarnya sendiri');
});

test('server tak menjawab: jangan menggerbang, dan jangan simpan kegagalannya', async () => {
    globalThis.fetch = async () => {
        throw new Error('offline');
    };
    assert.equal(await isCoreGateArmed(), false);

    // Blip saat boot tak boleh mematikan gerbang sampai tab di-reload —
    // permintaan berikutnya bertanya lagi.
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket'] });
    assert.equal(await isCoreGateArmed(), true);
});

test('respons bukan ok (mis. 500): perlakukan seperti tak terjawab', async () => {
    mockStatus(null, { ok: false });

    assert.equal(await isCoreGateArmed(), false);
    assert.equal(await isRecoverySurface('dmarket'), false);
});

// --- Surface desktop yang disembunyikan (bukan diganti gerbang satu per satu) ---

const SLUGS = ['metrics', 'ai-chat', 'greeting'];
const coreTakBerlisensi = async () => false;
const coreBerlisensi = async () => true;

test('gerbang menyala + core tak berlisensi: surface non-pemulihan disembunyikan', async () => {
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket', 'metrics'] });

    const blocked = await surfacesBlockedByCoreGate(SLUGS, coreTakBerlisensi);

    assert.equal(blocked.has('metrics'), false, 'metrics permukaan pemulihan — harus tetap terlihat');
    assert.equal(blocked.has('ai-chat'), true);
    assert.equal(blocked.has('greeting'), true);
});

test('core berlisensi: tak ada yang disembunyikan walau gerbang menyala', async () => {
    mockStatus({ core_gate: true, recovery_surfaces: ['dmarket'] });

    const blocked = await surfacesBlockedByCoreGate(SLUGS, coreBerlisensi);

    assert.equal(blocked.size, 0);
});

test('gerbang mati: tak ada yang disembunyikan, dan lisensi tak perlu ditanya', async () => {
    mockStatus({ core_gate: false, recovery_surfaces: ['dmarket'] });

    let ditanya = false;
    const blocked = await surfacesBlockedByCoreGate(SLUGS, async () => {
        ditanya = true;
        return false;
    });

    assert.equal(blocked.size, 0);
    assert.equal(ditanya, false, 'gerbang mati tak boleh memicu pertanyaan lisensi sama sekali');
});

test('server bisu: desktop tampil utuh, bukan kosong', async () => {
    globalThis.fetch = async () => {
        throw new Error('offline');
    };

    const blocked = await surfacesBlockedByCoreGate(SLUGS, coreTakBerlisensi);

    assert.equal(blocked.size, 0, 'gagal bertanya tak boleh mengosongkan desktop');
});
