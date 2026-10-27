// Notifier panggilan masuk lintas-shell — AKTIF selama tab workspace hidup, LEPAS dari
// apakah window DChat sedang terbuka. Listener call yang cuma di-wire di dalam window
// DChat (App.svelte) mati begitu window ditutup, sehingga offer yang datang saat itu
// tak ada yang dengar. Di sini kita dengar event 'signal' di level kernel: kalau window
// DChat SEDANG terbuka, plugin yang urus (no-op di sini); kalau TERTUTUP, tampilkan
// Notification OS + simpan offer sbg PENDING, lalu App.svelte men-drain offer itu saat
// window dibuka (takePendingCallOffer) → onCallSignal menyambung panggilan.
//
// Batas realistis: signaling WebRTC (offer/ICE) butuh KEDUA peer online — ini wajar untuk
// panggilan live; fitur ini bukan "simpan panggilan untuk nanti", cuma memastikan offer
// yang datang saat window tutup tetap kedengaran. ICE yang datang sebelum window mount bisa
// terlewat (sama seperti perilaku saat window blur sebelumnya) — diterima untuk v1.
import { get } from 'svelte/store';
import p2p from '../p2p/client.js';
import { warn } from '../lib/log.js';
import { isCallHandlerWindow } from '../lib/callWindow.js';
import { windows, openWindow } from './windowStore.js';

const DCHAT_SLUG = 'dchat';
const OFFER_TTL_MS = 30000; // selaras RING_TIMEOUT_MS di CallPanel.svelte

let permission = typeof Notification !== 'undefined' ? Notification.permission : 'denied';
let started = false;

// Offer yang menunggu di-drain oleh App.svelte saat window DChat dibuka dari notifikasi.
let pending = null; // { evt: {from, data}, at: epochMs }

/** Apakah window utama DChat sedang ada (terbuka/minimized = plugin masih mounted → dia yang urus). */
function dchatWindowOpen() {
    try { return get(windows).some((w) => isCallHandlerWindow(w, DCHAT_SLUG)); } catch (_) { return false; }
}

/**
 * Ambil (dan bersihkan) offer panggilan yang tertunda, atau null kalau tak ada/kedaluwarsa.
 * Dipanggil App.svelte saat mount supaya panggilan tersambung setelah window dibuka.
 */
export function takePendingCallOffer() {
    if (!pending) return null;
    const fresh = Date.now() - pending.at < OFFER_TTL_MS;
    const evt = pending.evt;
    pending = null;
    return fresh ? evt : null;
}

export function initP2pCallNotify() {
    if (started) return;
    started = true;

    if (typeof Notification !== 'undefined' && permission === 'default') {
        Notification.requestPermission().then((p) => { permission = p; }).catch(() => {});
    }

    p2p.on('signal', (evt) => {
        const data = evt?.data || {};
        if (data.t !== 'offer') return;        // cuma offer yg relevan untuk "ada panggilan masuk"
        if (dchatWindowOpen()) return;         // window ada → plugin onCallSignal yg urus

        pending = { evt, at: Date.now() };     // simpan supaya App bisa drain saat dibuka

        if (typeof Notification === 'undefined' || permission !== 'granted') {
            // Tanpa izin OS-notif, tetap buka window supaya prompt Terima/Tolak muncul.
            try { openWindow({ pluginSlug: DCHAT_SLUG }); } catch (e) { warn('p2pCallNotify', 'gagal membuka window DChat utk offer masuk', e); }
            return;
        }
        try {
            const kindLabel = data.kind === 'screen' ? 'membagikan layar' : data.kind === 'voice' ? 'panggilan suara' : 'panggilan video';
            const n = new Notification('DChat — panggilan masuk', {
                body: `Seseorang memulai ${kindLabel}. Klik untuk menjawab.`,
                tag: 'dchat-call',
            });
            n.onclick = () => {
                window.focus();
                try { openWindow({ pluginSlug: DCHAT_SLUG }); } catch (e) { warn('p2pCallNotify', 'gagal membuka window DChat dari klik notifikasi', e); }
                n.close();
            };
        } catch (_) { /* fallback: tetap buka window */ try { openWindow({ pluginSlug: DCHAT_SLUG }); } catch (__) {} }
    });
}
