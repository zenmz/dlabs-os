// ctx.assistant wiring: the widget declaring an embed surface that provides the assistant, mounted with a widget ctx owned by the host window.
import { get } from 'svelte/store';
import { ensureCatalog, locale } from '@dlabsos/i18n';
import { listWidgetSurfaces, loadWidget } from './widgetLoader.js';
import { buildCtx } from '../sdk/buildCtx.js';
import { license } from '../license/client.js';
import { createAssistant } from '../lib/assistantEmbed.js';

/** `dialogKey` is the host window id, so the assistant's confirmations close with that window. */
export function assistantFor(dialogKey) {
    return createAssistant({
        surfaces: listWidgetSurfaces,
        allowed: async (s) => !(s.license?.required && s.license?.product_id) || (await license.require(s.license.product_id)).allowed,
        load: async (s) => {
            const bundle = await loadWidget(s.slug);
            await ensureCatalog(s.slug, get(locale));
            return bundle;
        },
        buildCtx: (s, args) => buildCtx({ slug: s.slug, kind: 'embed', dialogKey, surfaceId: s.id, apiBase: s.apiBase, args, manifest: s }),
    });
}
