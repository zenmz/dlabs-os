import { writable } from 'svelte/store';
import { swallow, warn } from '../lib/log.js';

const STORAGE_KEY = 'workspace.background.v1';
const API_URL = '/api/desktop-preferences/background';

// Default: iridescent AI/future gradient (Codioful, Unsplash), used until the user picks a photo via right-click → Change Background.
export const DEFAULT_PHOTO_URL = 'https://images.unsplash.com/photo-1579546929518-9e396f3cc809?auto=format&fit=crop&w=2400&q=70';

function loadPersisted() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        return raw ? JSON.parse(raw) : null;
    } catch (e) {
        warn('backgroundStore', 'corrupt background localStorage cache, discarded', e);
        return null;
    }
}

// localStorage cache gives an instant initial value (no flash to default while the backend fetch runs); the backend (Setting `desktop_background`) stays the final source of truth, including changes by the AI assistant via MCP tool desktop.set_background.
export const background = writable(loadPersisted());

// Server upload cap in bytes (from GET background); null until loaded.
export let maxUploadBytes = null;

background.subscribe((value) => {
    try {
        if (value) {
            localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
        } else {
            localStorage.removeItem(STORAGE_KEY);
        }
    } catch {
        // localStorage unavailable: the choice simply is not persisted.
    }
});

fetch(API_URL)
    .then((r) => r.json())
    .then((data) => {
        background.set(data.background ?? null);
        if (data.max_upload_bytes) maxUploadBytes = data.max_upload_bytes;
    })
    .catch(swallow('backgroundStore', 'failed to load background preference — using localStorage cache'));

// photo: { full, photographer, photographer_url, download_location }
export function setBackground(photo) {
    background.set(photo);
    if (photo?.download_location) {
        fetch('/api/unsplash/track-download', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ download_location: photo.download_location }),
        }).catch(swallow('backgroundStore', 'failed to send Unsplash download attribution'));
    }
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify(photo),
    }).catch(swallow('backgroundStore', 'failed to save background — still applied this session'));
}

// file: an image File from <input type="file">; the backend stores it and returns the new background.
// PHP's stock upload_max_filesize; the target when the server cap has not loaded yet.
const FALLBACK_MAX_BYTES = 2 * 1024 * 1024;
const MAX_EDGE = 3840;

const toBlob = (canvas, quality) => new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', quality));

// Re-encodes as JPEG, lowering quality then dimensions until the result fits maxBytes; null if it never does.
export async function compressImage(file, maxBytes) {
    const bitmap = await createImageBitmap(file);
    let scale = Math.min(1, MAX_EDGE / Math.max(bitmap.width, bitmap.height));
    try {
        for (let pass = 0; pass < 8; pass++) {
            const canvas = document.createElement('canvas');
            canvas.width = Math.round(bitmap.width * scale);
            canvas.height = Math.round(bitmap.height * scale);
            canvas.getContext('2d').drawImage(bitmap, 0, 0, canvas.width, canvas.height);
            for (const quality of [0.9, 0.8, 0.7, 0.6]) {
                const blob = await toBlob(canvas, quality);
                if (blob && blob.size <= maxBytes) {
                    return new File([blob], file.name.replace(/\.[^.]+$/, '') + '.jpg', { type: 'image/jpeg' });
                }
            }
            scale *= 0.75;
        }
        return null;
    } finally {
        bitmap.close();
    }
}

// file: an image File from <input type="file">; oversize images are compressed first, then the backend stores it.
export async function uploadBackground(file) {
    const max = maxUploadBytes ?? FALLBACK_MAX_BYTES;
    let upload = file;
    if (file.size > max) {
        upload = await compressImage(file, max);
        if (!upload) throw Object.assign(new Error('too large'), { status: 413, size: file.size, max });
    }
    const body = new FormData();
    body.append('image', upload);
    const res = await fetch(`${API_URL}/upload`, { method: 'POST', headers: { Accept: 'application/json', 'X-DLabsOS-Request': '1' }, body });
    const data = await res.json().catch(() => null);
    if (!res.ok) throw Object.assign(new Error(data?.message ?? `HTTP ${res.status}`), { status: res.status, size: upload.size, max });
    background.set(data.background);
}

export function resetBackground() {
    background.set(null);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ reset: true }),
    }).catch(swallow('backgroundStore', 'failed to reset background — still applied this session'));
}
