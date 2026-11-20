import { mount, unmount } from 'svelte';
import DiagramView from './DiagramView.svelte';
import { diagramKindOf } from '../../../lib/diagram.js';

const hydrated = new WeakSet();

/** Hydrates markdown.js `data-dlabsos-diagram` placeholders into DiagramView; call again after `{@html}` changes. The returned function destroys instances and restores the placeholder content. */
export function hydrateDiagrams(rootEl) {
    const mounted = [];
    for (const el of rootEl?.querySelectorAll?.('[data-dlabsos-diagram]') ?? []) {
        if (hydrated.has(el)) continue;
        const kind = diagramKindOf(el.getAttribute('data-dlabsos-diagram'));
        if (!kind) continue;
        let source;
        try {
            source = decodeURIComponent(el.getAttribute('data-source') ?? '');
        } catch {
            continue;
        }
        hydrated.add(el);
        const original = [...el.childNodes];
        el.replaceChildren();
        mounted.push({ el, original, instance: mount(DiagramView, { target: el, props: { kind, source } }) });
    }
    return () => {
        for (const { el, original, instance } of mounted.splice(0)) {
            unmount(instance);
            el.replaceChildren(...original);
            hydrated.delete(el);
        }
    };
}
