import { writable } from 'svelte/store';
import { swallow } from '../lib/log.js';

// SKIN = sumbu tema kustom, ORTOGONAL terhadap mode light/dark/auto (themeStore.js).
// Mode ngurus terang/gelap; skin cuma override token --dlabsos-* di atasnya
// (accent overlay, mis. Mickey) atau override lebih luas (mis. Terminal:
// warna+radius+font+shadow). Nilai 'default' = tanpa skin (cuma base + mode).
//
// Beda dari themeStore: skin di-load RUNTIME sebagai file CSS terpasang
// (resources/themes/{slug}/theme.css) yang di-inject via <link>, BUKAN di-bundle
// build-time. Jadi install/switch tema instan tanpa `npm run build`. Tema =
// CSS murni yang override custom properties, tak butuh Svelte/Tailwind compile.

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

// Preferensi skin. localStorage = cache instan (anti-flash saat boot), backend
// (Setting `desktop_skin`) tetap sumber kebenaran final (dipakai lintas sesi).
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

// Terapkan skin: set atribut body[data-skin] + swap <link> ke CSS tema. Selektor
// tema (body[data-skin='x'], spesifisitas 0,1,1) + <link> dimuat SETELAH app.css,
// jadi override token-nya menang atas definisi base/mode tanpa !important.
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

    // Animasi pergantian halus (reuse kelas theme-transition dari app.css) — hanya
    // saat ganti nyata, bukan render awal. Cuma properti warna/bayangan (radius/font
    // snap seketika, itu wajar).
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
        // localStorage tak tersedia — skin cukup tak ter-persist.
    }
    applySkin(value);
});

// Backend = sumber kebenaran final (menimpa cache localStorage saat boot).
fetch(API_URL)
    .then((r) => r.json())
    .then((data) => {
        if (typeof data.skin === 'string') skin.set(data.skin);
    })
    .catch(swallow('skinStore', 'gagal memuat preferensi skin — pakai cache localStorage'));

export function setSkin(value) {
    skin.set(value);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ skin: value }),
    }).catch(swallow('skinStore', 'gagal menyimpan skin — tetap kepakai di sesi ini'));
}
