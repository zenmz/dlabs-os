// Core toast/snackbar — global transient notifications on svelte-sonner. Plugins/widgets call
// ctx.ui.toast(...) (wired in Window.svelte + widgetContext); the presenter is ToastHost.svelte.
import { toast as sonner } from 'svelte-sonner';

const FN = {
    success: sonner.success,
    danger: sonner.error,
    warn: sonner.warning,
    info: sonner.info,
};

/**
 * Show a toast. `arg` is a string (message) or an object:
 *   { message, variant='info'|'success'|'warn'|'danger', duration=3200 (ms; 0 = sticky), title,
 *     action: { label, onClick } }
 * `action` is passed to svelte-sonner as-is. Returns a manual dismiss function.
 */
export function toast(arg) {
    const opts = typeof arg === 'string' ? { message: arg } : arg || {};
    const { message = '', variant = 'info', duration = 3200, title = '', action = undefined } = opts;
    const fn = FN[variant] || sonner;
    const d = duration === 0 ? Infinity : duration;
    // With a title it becomes the heading and message the description; otherwise message is the main text.
    const id = title ? fn(title, { description: message, duration: d, action }) : fn(message, { duration: d, action });
    return () => sonner.dismiss(id);
}
