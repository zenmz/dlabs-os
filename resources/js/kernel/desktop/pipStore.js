// PiP (picture-in-picture) mengambang milik core — plugin TIDAK membangun overlay/drag/
// posisi sendiri, cukup `ctx.ui.pip.show(component, props)`/`ctx.ui.pip.hide()`
// (di-wire di Window.svelte lewat pipFor()). PipHost.svelte (dirender sekali oleh
// Desktop.svelte) yang benar-benar merender chrome (posisi, drag, tombol sembunyikan)
// dan memiliki tiap entri. Beda dari dialogStore.js: PiP PERSISTEN & imperatif (plugin
// yang kontrol kapan tampil/hilang, mis. selama call video aktif & window blur), bukan
// one-shot berbasis Promise seperti dialog/confirm.
import { writable } from 'svelte/store';

export const pips = writable([]); // [{ windowId, component, props }]

/** Dibuat oleh Window.svelte per plugin window (`pipFor(win.id)`), diekspos ke plugin
 *  lewat `ctx.ui.pip`. Satu window cuma boleh punya SATU pip aktif (show menggantikan). */
export function pipFor(windowId) {
    return {
        show(component, props = {}) {
            pips.update((list) => [...list.filter((p) => p.windowId !== windowId), { windowId, component, props }]);
        },
        hide() {
            pips.update((list) => list.filter((p) => p.windowId !== windowId));
        },
    };
}

/** Dipanggil Window.svelte di onDestroy — window ditutup → PiP miliknya ikut hilang. */
export function clearPipForWindow(windowId) {
    pips.update((list) => list.filter((p) => p.windowId !== windowId));
}
