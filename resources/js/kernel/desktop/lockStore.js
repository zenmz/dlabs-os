import { writable } from 'svelte/store';
import { swallow, warn } from '../lib/log.js';

// Kunci layar (PIN) — kunci layar UX ala macOS, bukan auth (lihat LockService.php).
// State awal dibaca dari window.__DLABS_BOOT__ (di-inline DesktopController) supaya
// gerbang render Desktop.svelte tahu kondisi lock SEBELUM fetch apa pun — hindari
// flash desktop di belakang lock.

const boot = (typeof window !== 'undefined' && window.__DLABS_BOOT__) || {};

export const pinEnabled = writable(!!boot.lockEnabled);
export const idleMinutes = writable(Number(boot.idleMinutes) || 0);
export const pinLength = writable(Number(boot.pinLength) || 6);
export const displayName = writable(boot.displayName || '');

// Mulai TERKUNCI pada tiap fresh page-load bila PIN aktif (analogi macOS
// reboot → login). Unlock hanya lewat verifikasi PIN yang benar.
export const locked = writable(!!boot.lockEnabled);

export function lock() {
    locked.set(true);
}

export function unlock() {
    locked.set(false);
}

// Fire-and-forget: tiap kali `locked` berubah (manual lock/unlock ATAU idle
// auto-lock di bawah), lapor ke server — satu-satunya sinyal "user di depan
// desktop" yang dipakai proxy AI HUMAN→AI (lihat P2pService::isAway()).
if (typeof window !== 'undefined') {
    locked.subscribe((v) => {
        fetch('/api/lock/presence', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ state: v ? 'locked' : 'unlocked' }),
        }).catch(swallow('lockStore', 'gagal mengirim sinyal presence lock'));
    });
}

// Verifikasi PIN ke backend (endpoint di-throttle 5/menit). Mengembalikan
// { ok, throttled, offline } — throttled true kalau kena 429 (terlalu banyak
// percobaan). `offline` true kalau jawaban server sama sekali tak bisa dipercaya
// (network error, HTTP non-2xx selain 429, atau body bukan JSON) — BEDA dari
// `ok:false` biasa (server memang menjawab PIN-nya salah). Tanpa pembeda ini,
// server yang sedang reload/down bikin PIN yang BENAR terlihat "salah" di
// LockScreen — persis titik paling sensitif untuk pesan yang menyesatkan.
export async function verifyPin(pin) {
    let res;
    try {
        res = await fetch('/api/lock/verify', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ pin }),
        });
    } catch (e) {
        warn('lockStore', 'gagal menghubungi server saat verifikasi PIN', e);
        return { ok: false, throttled: false, offline: true };
    }

    if (res.status === 429) return { ok: false, throttled: true, offline: false };

    if (!res.ok) {
        warn('lockStore', `verifikasi PIN gagal — server balas ${res.status}`);
        return { ok: false, throttled: false, offline: true };
    }

    const data = await res.json().catch((e) => {
        warn('lockStore', 'balasan verifikasi PIN bukan JSON valid', e);
        return null;
    });
    if (!data) return { ok: false, throttled: false, offline: true };

    return { ok: !!data.ok, throttled: false, offline: false };
}

// --- Idle auto-lock ---------------------------------------------------------
// Setelah `idleMinutes` menit tanpa aktivitas, layar terkunci sendiri (skip
// bila 0/mati atau PIN belum aktif). Timer tidak di-arm saat sudah terkunci.
if (typeof window !== 'undefined') {
    let enabled = !!boot.lockEnabled;
    let idleMs = (Number(boot.idleMinutes) || 0) * 60000;
    let isLocked = !!boot.lockEnabled;
    let timer = null;

    const arm = () => {
        if (timer) clearTimeout(timer);
        timer = null;
        if (!enabled || isLocked || idleMs <= 0) return;
        timer = setTimeout(() => locked.set(true), idleMs);
    };

    pinEnabled.subscribe((v) => { enabled = v; arm(); });
    idleMinutes.subscribe((v) => { idleMs = (Number(v) || 0) * 60000; arm(); });
    locked.subscribe((v) => { isLocked = v; arm(); });

    for (const ev of ['pointerdown', 'keydown', 'pointermove', 'wheel']) {
        window.addEventListener(ev, arm, { passive: true });
    }
}
