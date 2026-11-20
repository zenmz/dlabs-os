import { writable } from 'svelte/store';
import { swallow } from '../lib/log.js';

// Skin = custom theme axis orthogonal to light/dark/auto (themeStore.js): overrides --dlabsos-* tokens on top of the mode.
// 'default' means no skin. Skins load at runtime as installed CSS (resources/themes/{slug}/theme.css) via <link>, not bundled.

const STORAGE_KEY = 'workspace.skin.v1';
const API_URL = '/api/desktop-preferences/skin';
const LINK_ID = 'dlabsos-skin-css';

function loadPersisted() {
    try {
        return localStorage.getItem(STORAGE_KEY) || 'default';
    } catch {
        return 'default';
    }
}

// localStorage is an instant cache (anti-flash on boot); the backend Setting `desktop_skin` is the source of truth.
export const skin = writable(loadPersisted());

let firstApply = true;
let animTimer;
const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

function ensureLink() {
    let link = document.getElementById(LINK_ID);
    if (!link) {
        link = document.createElement('link');
        link.id = LINK_ID;
        link.rel = 'stylesheet';
        document.head.appendChild(link);
    }
    return link;
}

// Apply: set body[data-skin] and swap the theme <link>; it loads after app.css so its tokens win without !important.
function applySkin(slug) {
    const link = ensureLink();
    const target = slug && slug !== 'default' ? slug : null;

    if (!target) {
        delete document.body.dataset.skin;
        link.removeAttribute('href');
    } else {
        document.body.dataset.skin = target;
        const href = `/api/themes/${encodeURIComponent(target)}/css`;
        if (link.getAttribute('href') !== href) link.setAttribute('href', href);
    }

    // Smooth transition (theme-transition class from app.css), only on real changes, not the initial render.
    if (firstApply) {
        firstApply = false;
        return;
    }
    if (prefersReducedMotion.matches) return;
    document.body.classList.add('theme-transition');
    clearTimeout(animTimer);
    animTimer = setTimeout(() => document.body.classList.remove('theme-transition'), 450);
}

skin.subscribe((value) => {
    try {
        localStorage.setItem(STORAGE_KEY, value);
    } catch {
        // localStorage unavailable; the skin just is not persisted.
    }
    applySkin(value);
});

// Backend is the final source of truth (overrides the localStorage cache on boot).
fetch(API_URL)
    .then((r) => r.json())
    .then((data) => {
        if (typeof data.skin === 'string') skin.set(data.skin);
    })
    .catch(swallow('skinStore', 'failed to load skin preference; using localStorage cache'));

export function setSkin(value) {
    skin.set(value);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ skin: value }),
    }).catch(swallow('skinStore', 'failed to save skin; still applied this session'));
}
