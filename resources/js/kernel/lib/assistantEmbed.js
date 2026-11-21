// Pure ctx.assistant logic; desktop/assistant.js injects the widget surfaces, bundle loader, license check and widget ctx.

/** The widget surface that embeds the assistant chat: `kind: "embed"`, `provides: "assistant"`. */
export function findAssistantSurface(surfaces) {
    return (surfaces ?? []).find((s) => s?.kind === 'embed' && s?.provides === 'assistant') ?? null;
}

/**
 * @param {object} deps
 * @param {() => Array<object>} deps.surfaces
 * @param {(surface: object) => Promise<{mountSurface: Function, unmountSurface?: Function}>} deps.load
 * @param {(surface: object, args: object) => object} deps.buildCtx
 * @param {(surface: object) => Promise<boolean>} [deps.allowed]
 */
export function createAssistant({ surfaces, load, buildCtx, allowed = async () => true }) {
    return {
        available: () => findAssistantSurface(surfaces()) !== null,

        /** Mounts into `el`; returns at once with `ready` (rejects when unavailable) and an idempotent `destroy()`. `onTurnEnd` runs after every reply. */
        mount(el, { scope = null, focus = null, title = null, onTurnEnd = null } = {}) {
            const surface = findAssistantSurface(surfaces());
            let bundle = null;
            let destroyed = false;

            const ready = (async () => {
                if (!surface) throw new Error('No assistant is installed.');
                if (!(await allowed(surface))) throw new Error('The assistant is not licensed on this node.');
                const loaded = await load(surface);
                if (destroyed) return;
                bundle = loaded;
                bundle.mountSurface(surface.id, el, buildCtx(surface, { scope, focus, title, onTurnEnd }));
            })();
            // a caller that never awaits `ready` must not leave an unhandled rejection behind
            ready.catch(() => {});

            return {
                ready,
                destroy() {
                    destroyed = true;
                    bundle?.unmountSurface?.(surface.id, el);
                    bundle = null;
                },
            };
        },
    };
}
