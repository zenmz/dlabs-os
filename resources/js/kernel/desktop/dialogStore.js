// Dialog/modal milik core — plugin TIDAK membangun overlay/backdrop/drag
// sendiri, cukup panggil ctx.ui.confirm()/ctx.ui.dialog() (dikirim Window.svelte
// lewat confirmFor()/openDialogFor() di bawah). DialogHost.svelte (di-render
// sekali oleh Desktop.svelte) yang benar-benar merender dan memiliki tiap entri.
// Lihat docs/00-reference/50-workspace/00-desktop-kernel.md bagian "Dialog & konfirmasi".
import { writable } from 'svelte/store';

// writable POLOS (bukan persist) — `resolve`/`component` adalah reference JS,
// bukan data yang bisa/perlu diserialisasi ke localStorage.
export const dialogs = writable([]);

let seq = 0;

function push(entry) {
    const id = ++seq;
    return new Promise((resolve) => {
        dialogs.update((list) => [...list, { id, resolve, ...entry }]);
    }).finally(() => {
        dialogs.update((list) => list.filter((d) => d.id !== id));
    });
}

/**
 * Dibuat oleh Window.svelte per plugin window (`confirmFor(windowId)`), plugin
 * memakainya lewat `ctx.ui.confirm({ message, confirmWord?, confirmLabel? })`.
 * Resolve `true` kalau user konfirmasi, `false` kalau batal/backdrop/window ditutup.
 */
export function confirmFor(windowId) {
    return ({ message, confirmWord = null, confirmLabel = 'Konfirmasi', dismissible = true }) =>
        push({ windowId, kind: 'confirm', message, confirmWord, confirmLabel, dismissible });
}

/**
 * Dibuat oleh Window.svelte per plugin window (`openDialogFor(windowId)`), plugin
 * memakainya lewat `ctx.ui.dialog({ title, component, props, actions, width, wide, chrome })`.
 *
 * - `component`: komponen Svelte plugin (isi dialog) — WAJIB.
 * - `actions`: array `{ label, variant, onClick(close), submit? }`, dirender core di footer standar.
 * - `chrome`: default `true` (shell standar: title bar + body + actions). `false` =
 *   mekanisme override — core cuma sediakan backdrop+drag+posisi+z-index+lifecycle,
 *   `component` merender seluruh isi termasuk header/footer-nya sendiri.
 * - `dismissible`: default `true`. `false` = Escape & klik backdrop tidak menutup.
 *
 * KEYBOARD (dimiliki core, lihat Modal.svelte): Enter di input satu baris meng-klik
 * tombol default — yaitu action pertama yang `submit: true`, atau (kalau tak diset)
 * yang `variant` `primary`/`danger`. Enter di `<textarea>` tetap newline;
 * Cmd/Ctrl+Enter men-submit dari mana pun. Escape menutup, Tab terkurung di dalam
 * panel, dan field pertama (atau `[data-autofocus]`) difokuskan otomatis.
 *
 * Body dialog yang merender footer-nya SENDIRI (bukan lewat `actions`) cukup memberi
 * `type="submit"` pada tombol utamanya — dan JANGAN membungkus dirinya dengan
 * `<form>` lagi (form bersarang tak sah). Ini berlaku juga untuk `chrome: false`:
 * panelnya memang bukan `<form>`, tapi Modal punya jaring pengaman Enter yang
 * meng-klik tombol default yang sama, jadi perilakunya seragam.
 *
 * Resolve dengan value yang dikirim lewat `close(value)` dari dalam dialog
 * (default `undefined` kalau ditutup lewat backdrop/window closed).
 */
export function openDialogFor(windowId) {
    return ({ title = null, component, props = {}, actions = null, width, size = null, wide = false, chrome = true, dismissible = true }) =>
        push({ windowId, kind: 'custom', title, component, props, actions, width, size, wide, chrome, dismissible });
}

/** Dipanggil Window.svelte di onDestroy — bersihkan dialog "hantu" milik window yang ditutup. */
export function closeDialogsForWindow(windowId) {
    dialogs.update((list) => {
        list.filter((d) => d.windowId === windowId).forEach((d) => d.resolve(false));
        return list.filter((d) => d.windowId !== windowId);
    });
}
