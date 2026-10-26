// Kontrak `ctx` yang diberikan kernel ke tiap surface widget saat mountSurface().
// Tujuannya MEMUTUS import langsung dari paket widget ke internal kernel
// (windowStore/themeStore/dialogStore) supaya widget benar-benar berdiri sendiri
// & bisa di-pack. Widget cukup bergantung pada bentuk ctx ini, bukan path modul.
import { openWindow } from './windowStore.js';
import { resolvedTheme } from './themeStore.js';
import { confirmFor, openDialogFor } from './dialogStore.js';
import { toast } from './toastStore.js';
import { p2p } from '../p2p/client.js';
import { license } from '../license/client.js';
import { chromeFor } from './windowChromeStore.js';
import { locale, availableLocales, scopedT } from '@dlabsos/i18n';
// setLocale PERSIST (bukan runtime-only dari '@dlabsos/i18n') — ctx.i18n.setLocale
// yang dipanggil widget harus ikut ter-simpan ke Setting server-side. Lihat localeStore.js.
import { setLocale } from './localeStore.js';

/**
 * @param {object} opts
 * @param {string} opts.dialogKey  key scope dialog — windowId (window surface) atau
 *                                 synthetic `widget:<slug>:<surfaceId>` (rail/overlay).
 * @param {string|null} [opts.apiBase]  base URL API backend widget (kalau ada).
 * @param {string|null} [opts.windowId]  diisi HANYA untuk surface kind:'window' —
 *                                 rail/overlay tidak punya chrome window untuk diisi.
 * @param {string} opts.slug  slug widget — namespace katalog utk ctx.t (scopedT).
 * @param {object|array|null} [opts.args]  args window saat lahir (paritas ctx.args plugin); null di rail/overlay.
 */
export function buildWidgetCtx({ dialogKey, apiBase = null, windowId = null, slug, args = null }) {
    return {
        args,
        // Chrome window (footer + inspector kanan) — paritas dengan ctx plugin yang
        // dirakit di Window.svelte. Hanya ada untuk surface yang benar-benar hidup di
        // dalam window; di rail/overlay sengaja null supaya widget gagal terang-terangan
        // alih-alih diam-diam menulis status ke window yang bukan miliknya.
        window: windowId ? chromeFor(windowId) : null,
        // Buka window (mis. kartu metrics rail membuka window System Monitor) —
        // menggantikan import langsung ke kernel/windowStore.js dari dalam widget.
        openWindow,
        // Store subscribe-able (BUKAN snapshot) — widget yang butuh logika JS tema
        // subscribe ke sini. Untuk styling murni cukup pakai var(--dlabsos-*) yang sudah
        // inherit dari body[data-theme], tak perlu baca ctx.theme sama sekali.
        theme: resolvedTheme,
        // Dialog/konfirmasi milik core — widget panggil ctx.ui.confirm()/ctx.ui.dialog()
        // alih-alih membangun overlay sendiri (lihat dialogStore.js + DialogHost.svelte).
        ui: { confirm: confirmFor(dialogKey), dialog: openDialogFor(dialogKey), toast },
        // Core communication P2P bawaan — kapabilitas kernel yang dipakai widget/plugin
        // apa pun (chat, transfer, dst) tanpa import internal. Degrade halus bila daemon mati.
        p2p,
        // Entitlement lisensi — widget boleh cek fitur-tier sendiri via ctx.license.status().
        // openMarket butuh openWindow per-instance, jadi dikompos di sini (bukan dari
        // modul license/client.js yang module-level & tak punya akses openWindow).
        license: { ...license, openMarket: (productId) => openWindow({ pluginSlug: 'dmarket', args: { product_id: productId } }) },
        apiBase,
        // Terikat namespace = slug widget — sejajar ctx.t plugin di Window.svelte.
        t: scopedT(slug),
        i18n: { locale, availableLocales, setLocale },
    };
}
