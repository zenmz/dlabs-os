// Single safe-markdown policy for every `{@html}` consumer. `marked.use()` mutates a shared singleton,
// so per-package renderers would override each other depending on mount order.
// Raw HTML is escaped to literal text, never dropped (dropping swallows adjacent text), and link schemes are allow-listed.

import { diagramKindOf } from './diagram.js';

/** Allow-list of link/image schemes so unknown schemes fail closed; relative and anchor links cannot execute anything. */
export const isSafeHref = (href) => /^(https?:|mailto:|#|\/)/i.test(String(href ?? '').trim());

/** Minimal HTML escape; exported as the fallback while `marked` is still lazy-loading. */
export const escapeHtml = (text) =>
    String(text ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

// Still readable as a code block if the caller never runs `hydrateDiagrams`; URI encoding keeps `"`, `<`, `&` out of the attribute.
export function diagramPlaceholder(kind, text) {
    if (diagramKindOf(kind) !== kind) throw new TypeError(`Unknown diagram kind: ${kind}`);
    const code = String(text ?? '').replace(/\n$/, '');
    return `<div class="dlabsos-diagram-source" data-dlabsos-diagram="${kind}" data-source="${encodeURIComponent(code)}">`
        + `<pre><code class="language-${kind}">${escapeHtml(code)}\n</code></pre></div>\n`;
}

/** Same-origin image: a relative path, never a scheme or protocol-relative host. */
export const isSameOriginImage = (href) => /^\/(?!\/)/.test(String(href ?? '').trim());

/**
 * Marked renderer that neutralizes raw HTML (rendered as literal text) and unknown link schemes.
 * `link`/`image` delegate to the default renderer for allowed hrefs so marked's own escaping still applies.
 * @param {object} marked the `marked` module from `import('marked')` (needs `Renderer`)
 * @param {{remoteImages?: boolean}} [options] `remoteImages: false` renders off-site images as links: loading one would
 *   tell its host that the text was shown (and anything in the URL), without a click.
 */
export function safeRenderer(marked, { remoteImages = true } = {}) {
    const base = new marked.Renderer();
    const renderer = new marked.Renderer();

    // `token.raw`, not `token.text`: for blocks, raw holds the whole chunk marked consumed, which must stay visible.
    renderer.html = (token) => escapeHtml(token?.raw ?? token?.text ?? '');

    renderer.link = function (token) {
        return isSafeHref(token?.href)
            ? base.link.call(this, token)
            : this.parser.parseInline(token?.tokens ?? []);
    };

    renderer.image = function (token) {
        if (!isSafeHref(token?.href)) return token?.text ?? '';
        if (!remoteImages && !isSameOriginImage(token?.href)) {
            return base.link.call(this, { ...token, type: 'link', tokens: [{ type: 'text', raw: token?.text || token?.href, text: token?.text || token?.href }] });
        }
        return base.image.call(this, token);
    };

    renderer.code = function (token) {
        const kind = diagramKindOf(token?.lang);
        if (!kind) return base.code.call(this, token);
        try {
            return diagramPlaceholder(kind, token?.text);
        } catch {
            // encodeURIComponent throws on a lone surrogate; a plain code block beats a failed render.
            return base.code.call(this, token);
        }
    };

    return renderer;
}
