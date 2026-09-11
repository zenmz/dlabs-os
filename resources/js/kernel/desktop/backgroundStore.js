import { writable } from 'svelte/store';
import { swallow, warn } from '../lib/log.js';

const STORAGE_KEY = 'workspace.background.v1';
const API_URL = '/api/desktop-preferences/background';

// Default: gradient iridescent tema AI/future (Codioful, Unsplash) — dipakai
// selama user belum memilih foto sendiri lewat klik kanan → Ubah Background.
export const DEFAULT_PHOTO_URL = 'https://images.unsplash.com/photo-1579546929518-9e396f3cc809?auto=format&fit=crop&w=2400&q=70';

function loadPersisted() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        return raw ? JSON.parse(raw) : null;
    } catch (e) {
        warn('backgroundStore', 'cache localStorage background korup, dibuang', e);
        return null;
    }
}

// Cache localStorage dipakai sbg nilai awal instan (hindari flash ke default
// selagi fetch backend berjalan) — backend (Setting `desktop_background`) tetap
// sumber kebenaran final, termasuk saat diubah asisten AI lewat tool MCP
// desktop.set_background (yang tak bisa menjangkau localStorage browser).
export const background = writable(loadPersisted());

background.subscribe((value) => {
    try {
        if (value) {
            localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
        } else {
            localStorage.removeItem(STORAGE_KEY);
        }
    } catch {
        // localStorage tidak tersedia — pilihan cukup tidak ter-persist.
    }
});

fetch(API_URL)
    .then((r) => r.json())
    .then((data) => background.set(data.background ?? null))
    .catch(swallow('backgroundStore', 'gagal memuat preferensi background — pakai cache localStorage'));

// photo: { full, photographer, photographer_url, download_location }
export function setBackground(photo) {
    background.set(photo);
    if (photo?.download_location) {
        fetch('/api/unsplash/track-download', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ download_location: photo.download_location }),
        }).catch(swallow('backgroundStore', 'gagal mengirim atribusi download Unsplash'));
    }
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify(photo),
    }).catch(swallow('backgroundStore', 'gagal menyimpan background — tetap kepakai di sesi ini'));
}

export function resetBackground() {
    background.set(null);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ reset: true }),
    }).catch(swallow('backgroundStore', 'gagal mereset background — tetap kepakai di sesi ini'));
}
