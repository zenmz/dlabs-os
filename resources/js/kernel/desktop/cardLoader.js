// Kartu pesan beraksi: paket menyumbang UI ke dalam percakapan DChat tanpa DChat
// tahu-menahu isinya, dan tanpa satu paket meng-import paket lain.
//
// Pendaftarannya DEKLARATIF di manifest penyumbang (`"cards": ["package-offer"]`),
// bukan panggilan runtime: kernel yang memvalidasi, jadi `kind` tak bisa diklaim paket
// yang bukan pemiliknya. `kind` = `{slug}.{nama}` dan prefiksnya wajib sama dengan slug
// yang mendaftarkannya.
//
// Dibawa sebagai SENTINEL TEKS, bukan bentuk value baru di doc CRDT: value `msg:` punya
// dua bentuk yang sudah dipegang `DChatMessageMailboxListener` dan peer versi lama.
// Bentuk ketiga akan di-fold jadi teks kosong di jalur mailbox (tab tertutup) dan jadi
// gelembung kosong di peer lama — dua-duanya tanpa galat. Sentinel degradasinya jujur:
// yang tak mengenalinya melihat teksnya.
import { loadPlugin, pluginManifest, pluginSlugs } from './pluginLoader.js';
import { gateOrNull } from '../license/gateManifest.js';
import { buildWidgetCtx } from './widgetContext.js';
import { ensureCatalog, locale } from '@dlabsos/i18n';
import { get } from 'svelte/store';

const PREFIX = 'dlabsos:card:';
const KIND = /^([a-z][a-z0-9-]*)\.([a-z][a-z0-9-]*)$/;
const REF = /^[A-Za-z0-9_:-]{1,120}$/;

/** {kind,ref} → teks pesan yang dikirim lewat jalur pesan DChat biasa. */
export function encodeCard({ kind, ref }) {
    return PREFIX + JSON.stringify({ kind, ref });
}

/** Teks pesan → {kind,ref} atau null (bukan kartu / rusak / bentuk tak sah). */
export function parseCard(text) {
    if (typeof text !== 'string' || !text.startsWith(PREFIX)) return null;
    try {
        const p = JSON.parse(text.slice(PREFIX.length));
        if (KIND.test(p?.kind ?? '') && REF.test(String(p?.ref ?? ''))) {
            return { kind: p.kind, ref: String(p.ref) };
        }
    } catch (_) {}
    return null;
}

/**
 * Paket yang sah menyumbang `kind` ini, atau null.
 *
 * Dibatasi paket `protected`: kartu mount di origin yang sama, dengan sesi dan `ctx.p2p`
 * penuh, tanpa sandbox — jadi menerima kartu dari paket pihak ketiga sama dengan
 * menjalankan kode pihak ketiga di dalam permukaan tepercaya.
 */
function penyumbang(kind, field = 'cards') {
    const slug = KIND.exec(kind)?.[1];
    if (!slug) return null;

    const manifest = pluginManifest(slug);
    if (!manifest || manifest.protected !== true) return null;

    const daftar = manifest[field];
    if (!Array.isArray(daftar) || !daftar.includes(kind.slice(slug.length + 1))) return null;

    return { slug, manifest };
}

/**
 * Aksi yang paket sumbangkan ke header percakapan (`"threadActions": [...]` di manifest).
 * Permukaan yang menampungnya tak perlu tahu satu pun nama paket.
 */
export function listThreadActions() {
    const out = [];
    for (const slug of pluginSlugs()) {
        const manifest = pluginManifest(slug);
        if (!manifest || manifest.protected !== true) continue;
        for (const nama of manifest.threadActions ?? []) out.push(`${slug}.${nama}`);
    }
    return out;
}

export async function mountThreadAction(container, { kind, peerEndpointId, windowId, sendCard }) {
    return mountKe(container, kind, 'threadActions', 'mountThreadAction', { peerEndpointId }, windowId, sendCard);
}

const terpasang = new WeakMap();

/**
 * @returns {Promise<{ok: true} | {ok: false, reason: 'unknown-kind'|'license'|'load-failed', slug: ?string}>}
 *          Kegagalan DIKEMBALIKAN, tak dilempar: kartu yang tak bisa dimuat harus jadi
 *          baris netral di percakapan, bukan render pesan yang ikut jatuh.
 */
export async function mountCard(container, { kind, ref, windowId, sendCard }) {
    return mountKe(container, kind, 'cards', 'mountCard', { kind, ref }, windowId, sendCard);
}

async function mountKe(container, kind, field, entry, args, windowId, sendCard) {
    const sumber = penyumbang(kind, field);
    if (!sumber) return { ok: false, reason: 'unknown-kind', slug: KIND.exec(kind)?.[1] ?? null };

    // Kartu mount di dalam window paket LAIN, jadi gerbang lisensi window tak berlaku
    // untuknya. Tanpa baris ini, paket berbayar cukup mengirim kartu untuk dipakai penuh.
    if (await gateOrNull(sumber.manifest.license)) {
        return { ok: false, reason: 'license', slug: sumber.slug };
    }

    try {
        const modul = await loadPlugin(sumber.slug);
        if (typeof modul[entry] !== 'function') {
            return { ok: false, reason: 'unknown-kind', slug: sumber.slug };
        }
        await ensureCatalog(sumber.slug, get(locale));

        const ctx = buildWidgetCtx({
            dialogKey: windowId,
            apiBase: `/api/plugins/${sumber.slug}`,
            windowId,
            slug: sumber.slug,
        });

        // Satu-satunya jalan paket penyumbang menaruh kartu baru di percakapan.
        // Yang menyediakannya permukaan penampung (DChat), jadi paket tak pernah
        // menyentuh topic/CRDT milik orang lain.
        ctx.cards = { send: sendCard ?? (() => {}) };

        modul[entry](container, ctx, args);
        terpasang.set(container, { modul, entry });

        return { ok: true };
    } catch (e) {
        console.warn(`[card] ${kind} gagal dimuat`, e);

        return { ok: false, reason: 'load-failed', slug: sumber.slug };
    }
}

export function unmountCard(container) {
    const rec = terpasang.get(container);
    if (!rec) return;
    terpasang.delete(container);
    try {
        rec.modul[rec.entry === 'mountCard' ? 'unmountCard' : 'unmountThreadAction']?.(container);
    } catch (e) {
        console.warn('[card] gagal dibongkar', e);
    }
}
