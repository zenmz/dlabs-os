// Registry manifest plugin (dock) — paralel widgetLoader.js, tapi untuk plugin.
// Kernel butuh akses ke manifest plugin (mis. field `license`) di titik mount
// (Window.svelte), yang cuma pegang `pluginSlug` string — bukan manifest penuh.
//
// `load()` fetch `/api/plugins` sekali (idempoten, dicache module-level) — dipanggil
// Desktop.svelte saat boot (menggantikan fetch langsung yang sebelumnya cuma
// disimpan di local state komponen, jadi tak bisa dipakai file lain).
//
// PENTING untuk gerbang lisensi: `getManifest()` yang sinkron mengembalikan
// `null` untuk DUA hal yang sangat berbeda — "plugin tak dikenal" dan "registry
// belum/gagal dimuat". Window.svelte dulu menerjemahkan dua-duanya jadi LOLOS,
// jadi satu kegagalan `/api/plugins` (server restart, 500, atau di-block lewat
// devtools) mematikan seluruh gerbang tanpa jejak. Karena itu ada `ready()`:
// pemanggil yang menggerbang WAJIB menunggu jawaban yang benar-benar datang
// dari server, bukan menebak dari cache kosong.

let manifests = [];
let loadPromise = null;
let loaded = false;

/**
 * Fetch & cache daftar manifest plugin. Aman dipanggil berkali-kali.
 * Kegagalan TIDAK di-cache — percobaan berikutnya mencoba lagi, supaya satu
 * blip jaringan saat boot tak mengunci registry kosong seumur tab.
 */
export function load() {
    if (loadPromise) return loadPromise;
    loadPromise = fetch('/api/plugins')
        .then((r) => {
            if (!r.ok) throw new Error(`/api/plugins ${r.status}`);
            return r.json();
        })
        .then((data) => {
            manifests = Array.isArray(data) ? data : [];
            loaded = true;
            return manifests;
        })
        .catch((e) => {
            console.warn('[pluginRegistry] daftar manifest gagal dimuat', e);
            loadPromise = null;
            manifests = [];
            return manifests;
        });
    return loadPromise;
}

/**
 * Tunggu registry benar-benar terisi dari server.
 * @returns {Promise<boolean>} false = jawabannya tak pernah datang; pemanggil
 * yang menggerbang harus memperlakukan itu sebagai "tak bisa memutuskan",
 * bukan sebagai "tak ada lisensi yang diminta".
 */
export async function ready() {
    if (loaded) return true;
    await load();
    return loaded;
}

/** Manifest plugin per slug (sync — baca dari cache, null kalau belum `load()`/tak ketemu). */
export function getManifest(slug) {
    return manifests.find((m) => m?.slug === slug) ?? null;
}

export const pluginRegistry = { load, ready, getManifest };

export default pluginRegistry;
