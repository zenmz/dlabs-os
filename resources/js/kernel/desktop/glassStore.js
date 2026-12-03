import { writable } from 'svelte/store';
import { swallow, warn } from '../lib/log.js';

const STORAGE_KEY = 'workspace.glass.v1';
const API_URL = '/api/desktop-preferences/glass';

// Mirrors the app.css fallbacks; opacity differs per mode, so the slider starts from the active mode's default.
export const DEFAULT_BLUR = 4;
export const defaultOpacity = (mode) => (mode === 'dark' ? 0.42 : 0.24);

function loadPersisted() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        return raw ? JSON.parse(raw) : null;
    } catch (e) {
        warn('glassStore', 'corrupt glass localStorage cache, discarded', e);
        return null;
    }
}

// { opacity: 0..1, blur: px } or null (theme defaults). localStorage = instant value, backend Setting `desktop_glass` = source of truth.
export const glass = writable(loadPersisted());

glass.subscribe((value) => {
    const style = document.body.style;
    if (value) {
        style.setProperty('--dlabsos-liquid-alpha', String(value.opacity));
        style.setProperty('--dlabsos-liquid-blur-px', `${value.blur}px`);
    } else {
        style.removeProperty('--dlabsos-liquid-alpha');
        style.removeProperty('--dlabsos-liquid-blur-px');
    }
    try {
        if (value) localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
        else localStorage.removeItem(STORAGE_KEY);
    } catch {
        // localStorage unavailable: the choice is simply not cached.
    }
});

fetch(API_URL)
    .then((r) => r.json())
    .then((data) => glass.set(data.glass ?? null))
    .catch(swallow('glassStore', 'failed to load glass preference — using localStorage cache'));

let saveTimer;

function save(body) {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
        fetch(API_URL, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify(body),
        }).catch(swallow('glassStore', 'failed to save glass — still applied this session'));
    }, 300);
}

// Applied live on every slider move; the backend write is debounced.
export function setGlass(value) {
    glass.set(value);
    save(value);
}

export function resetGlass() {
    glass.set(null);
    save({ reset: true });
}
