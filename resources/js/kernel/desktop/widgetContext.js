// The `ctx` contract the kernel gives each widget surface in mountSurface(); it cuts direct widget imports of kernel internals so widgets stay standalone and packable.
import { openWindow } from './windowStore.js';
import { openIntent, canOpenIntent } from './intentStore.js';
import { resolvedTheme } from './themeStore.js';
import { confirmFor, openDialogFor } from './dialogStore.js';
import { toast } from './toastStore.js';
import { p2p } from '../p2p/client.js';
import { license } from '../license/client.js';
import { chromeFor } from './windowChromeStore.js';
import { locale, availableLocales, scopedT } from '@dlabsos/i18n';
// setLocale PERSISTS (not runtime-only from '@dlabsos/i18n') so a widget's ctx.i18n.setLocale is saved to the server-side Setting; see localeStore.js.
import { setLocale } from './localeStore.js';

/**
 * @param {object} opts
 * @param {string} opts.dialogKey  dialog scope key: windowId (window surface) or synthetic `widget:<slug>:<surfaceId>` (rail/overlay).
 * @param {string|null} [opts.apiBase]  widget backend API base URL, if any.
 * @param {string|null} [opts.windowId]  set ONLY for kind:'window' surfaces; rail/overlay have no window chrome.
 * @param {string} opts.slug  widget slug, the catalog namespace for ctx.t (scopedT).
 * @param {object|array|null} [opts.args]  window args at creation (parity with plugin ctx.args); null in rail/overlay.
 */
export function buildWidgetCtx({ dialogKey, apiBase = null, windowId = null, slug, args = null }) {
    return {
        args,
        // Window chrome (footer + right inspector), same as the plugin ctx built in Window.svelte; null in rail/overlay so widgets fail loudly instead of writing status to a window that isn't theirs.
        window: windowId ? chromeFor(windowId) : null,
        // Opens a window (e.g. a rail metrics card opening System Monitor) without importing kernel/windowStore.js.
        openWindow,
        // Opens a ScheduleSource `open_intent {slug, args}`, including kernel targets such as `core.tasks`.
        openIntent,
        canOpenIntent,
        // Subscribable store (not a snapshot) for widgets needing theme logic in JS; pure styling can use var(--dlabsos-*) inherited from body[data-theme].
        theme: resolvedTheme,
        // Core dialogs/confirm: widgets call ctx.ui.confirm()/ctx.ui.dialog() instead of building their own overlay (see dialogStore.js).
        ui: { confirm: confirmFor(dialogKey), dialog: openDialogFor(dialogKey), toast },
        // Built-in core P2P communication, usable without internal imports; degrades gracefully when the daemon is down.
        p2p,
        // License entitlement: widgets can check their own feature tier via ctx.license.status(); openMarket needs a per-instance openWindow, so it is composed here.
        license: { ...license, openMarket: (productId) => openWindow({ pluginSlug: 'dmarket', args: { product_id: productId } }) },
        apiBase,
        // Bound to the widget slug namespace, like the plugin ctx.t in Window.svelte.
        t: scopedT(slug),
        i18n: { locale, availableLocales, setLocale },
    };
}
