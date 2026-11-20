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
    .then((data) => background.set(data.background ?? null))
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

export function resetBackground() {
    background.set(null);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ reset: true }),
    }).catch(swallow('backgroundStore', 'failed to reset background — still applied this session'));
}
