import { derived, writable } from 'svelte/store';
import { swallow } from '../lib/log.js';

const STORAGE_KEY = 'workspace.theme.v1';
const API_URL = '/api/desktop-preferences/theme';
const media = window.matchMedia('(prefers-color-scheme: dark)');

function loadPersisted() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        return raw === 'light' || raw === 'dark' || raw === 'auto' ? raw : 'auto';
    } catch {
        return 'auto';
    }
}

// Preference: 'light' | 'dark' | 'auto'. The localStorage cache is the instant initial value (avoids theme flash); the backend Setting `desktop_theme` stays the source of truth (the AI assistant changes it via MCP).
export const theme = writable(loadPersisted());

theme.subscribe((value) => {
    try {
        localStorage.setItem(STORAGE_KEY, value);
    } catch {
        // localStorage unavailable (private mode etc.) — theme is just not persisted.
    }
});

fetch(API_URL)
    .then((r) => r.json())
    .then((data) => {
        if (data.theme === 'light' || data.theme === 'dark' || data.theme === 'auto') {
            theme.set(data.theme);
        }
    })
    .catch(swallow('themeStore', 'failed to load theme preference — using localStorage cache'));

const systemPrefersDark = writable(media.matches);
media.addEventListener('change', (event) => systemPrefersDark.set(event.matches));

// Value actually used for styling ('light'/'dark'); 'auto' follows prefers-color-scheme reactively.
export const resolvedTheme = derived(
    [theme, systemPrefersDark],
    ([$theme, $systemPrefersDark]) => ($theme === 'auto' ? ($systemPrefersDark ? 'dark' : 'light') : $theme),
);

// All desktop+plugin dark/light styling is driven by this one attribute, so mounted plugins inherit the same CSS vars.
// Smooth theme transition: on a real change (not initial render) add `theme-transition` briefly (~450ms), skipped for reduced motion.
let themeAnimTimer;
let firstThemeApply = true;
const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

resolvedTheme.subscribe((value) => {
    const changed = document.body.dataset.theme !== value;
    document.body.dataset.theme = value;

    if (firstThemeApply || !changed) {
        firstThemeApply = false;
        return;
    }
    if (prefersReducedMotion.matches) return;

    document.body.classList.add('theme-transition');
    clearTimeout(themeAnimTimer);
    themeAnimTimer = setTimeout(() => document.body.classList.remove('theme-transition'), 450);
});

export function setTheme(value) {
    theme.set(value);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ theme: value }),
    }).catch(swallow('themeStore', 'failed to save theme — still applied this session'));
}
