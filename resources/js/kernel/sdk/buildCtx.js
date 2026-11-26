// The one ctx builder for plugins and widgets; docs/00-reference/50-workspace/05-sdk.md.
import { derived } from 'svelte/store';
import { openWindow, windows, windowFocused } from '../desktop/windowStore.js';
import { openIntent, canOpenIntent } from '../desktop/intentStore.js';
import { resolvedTheme } from '../desktop/themeStore.js';
import { confirmFor, openDialogFor } from '../desktop/dialogStore.js';
import { toast } from '../desktop/toastStore.js';
import { pipFor } from '../desktop/pipStore.js';
import { chromeFor } from '../desktop/windowChromeStore.js';
import { assistantFor } from '../desktop/assistant.js';
import { p2p } from '../p2p/client.js';
import { license } from '../license/client.js';
import { translateApiError } from '../lib/apiError.js';
import { locale, availableLocales, scopedT } from '@dlabsos/i18n';
// Persisting setLocale (saved to the server Setting), not the runtime-only one from @dlabsos/i18n.
import { setLocale } from '../desktop/localeStore.js';
import { SDK_VERSION, grantsFor } from './capabilities.js';
import { createApi, createNotify, createSettings, createStorage, createWindows, scopeP2p } from './members.js';
import { notifyHost } from '../notify/host.js';

export { ApiError, SDK_HTTP_BASE } from './members.js';

const warnedLegacy = new Set();

const windowList = derived(windows, ($list) => $list.map((w) => ({ id: w.id, pluginSlug: w.pluginSlug, instanceKey: w.instanceKey ?? null, minimized: !!w.minimized })));

/**
 * @param {object} o
 * @param {string} o.slug  package slug; namespaces t, storage, mailbox label and the X-DLabsOS-Package header.
 * @param {'window'|'rail'|'overlay'|'embed'|'boot'} o.kind
 * @param {string} o.dialogKey  dialog scope: the window id, or `widget:<slug>:<surfaceId>` outside windows.
 * @param {string|null} [o.windowId]  only for kind 'window'.
 * @param {string|null} [o.surfaceId]
 * @param {string|null} [o.apiBase]  the package's own backend base URL.
 * @param {*} [o.args]
 * @param {object|null} [o.manifest]  package manifest; without "sdk" the package runs in legacy mode.
 */
export function buildCtx({ slug, kind, dialogKey, windowId = null, surfaceId = null, apiBase = null, args = null, manifest = null }) {
    const grants = grantsFor(manifest);
    const inWindow = kind === 'window' && !!windowId;

    if (grants.legacy && import.meta.env?.DEV && !warnedLegacy.has(slug)) {
        warnedLegacy.add(slug);
        console.warn(`[sdk] ${slug} has no "sdk" in manifest.json and runs in legacy mode with the full ctx.`);
    }

    const api = createApi(slug, apiBase, { translate: translateApiError });

    const ctx = {
        sdk: { version: SDK_VERSION, legacy: grants.legacy, capabilities: grants.capabilities, has: grants.has },
        identity: { slug, kind, windowId: inWindow ? windowId : null, surfaceId },
        args,
        t: scopedT(slug),
        i18n: { locale, availableLocales, setLocale },
        api,
        apiBase,
        ui: kind === 'boot'
            ? { toast }
            : { confirm: confirmFor(dialogKey), dialog: openDialogFor(dialogKey), toast, ...(inWindow ? { pip: pipFor(windowId) } : {}) },
        window: inWindow ? chromeFor(windowId) : null,
        openWindow: inWindow ? (opts) => openWindow({ parentWindowId: windowId, ...opts }) : openWindow,
        openIntent,
        canOpenIntent,
        theme: resolvedTheme,
        p2p: grants.legacy ? p2p : scopeP2p(p2p, slug, grants),
        license: { ...license, openMarket: (productId) => openWindow({ pluginSlug: 'dmarket', args: { product_id: productId } }) },
        settings: createSettings(api),
        notify: createNotify(api, slug, grants, notifyHost),
        storage: createStorage(slug),
    };

    if (grants.has('windows.observe')) {
        ctx.windows = createWindows({ list: windowList, focused: windowFocused });
    }

    if (inWindow) {
        ctx.windowId = windowId;
        ctx.assistant = assistantFor(windowId);
    }

    return ctx;
}
