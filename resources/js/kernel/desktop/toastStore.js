// Toast/snackbar milik core — notifikasi transien global (auto-dismiss), dibangun
// di atas svelte-sonner (stack ala macOS: pojok kanan atas, menumpuk,
// expand saat hover, tombol tutup per-item). Plugin/widget TIDAK membangun toast
// sendiri, cukup panggil ctx.ui.toast(...) (di-wire di Window.svelte + widgetContext).
// Presenter <Toaster> ada di ToastHost.svelte (dirender sekali oleh Desktop.svelte).
import { toast as sonner } from 'svelte-sonner';

const FN = {
    success: sonner.success,
    danger: sonner.error,
    warn: sonner.warning,
    info: sonner.info,
};

/**
 * Tampilkan toast. `arg` boleh string (pesan) atau objek:
 *   { message, variant='info'|'success'|'warn'|'danger', duration=3200 (ms; 0 = sticky), title,
 *     action: { label, onClick } }
 * `action` diteruskan apa adanya ke svelte-sonner (tombol di toast, mis. "Buka" utk fokus window).
 * Return fungsi dismiss manual.
 */
export function toast(arg) {
    const opts = typeof arg === 'string' ? { message: arg } : arg || {};
    const { message = '', variant = 'info', duration = 3200, title = '', action = undefined } = opts;
    const fn = FN[variant] || sonner;
    const d = duration === 0 ? Infinity : duration;
    // Kalau ada title, jadikan heading + message sebagai deskripsi; kalau tidak,
    // message jadi teks utama.
    const id = title ? fn(title, { description: message, duration: d, action }) : fn(message, { duration: d, action });
    return () => sonner.dismiss(id);
}
