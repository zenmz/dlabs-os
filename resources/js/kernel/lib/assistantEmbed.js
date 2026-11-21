// Pure ctx.assistant logic; desktop/assistant.js injects the widget surfaces, bundle loader, license check and widget ctx.

/** `error.code` of a rejected `ready`, so the host can say why in its own words. */
export const ASSISTANT_UNAVAILABLE = 'unavailable';
export const ASSISTANT_UNLICENSED = 'unlicensed';
export const ASSISTANT_NO_SCOPE = 'no_scope';

function refusal(code) {
    return Object.assign(new Error(`assistant ${code}`), { code });
}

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

        /** Mounts into `el`; returns at once with `ready` (rejects with a coded error) and an idempotent `destroy()`. `focus` is fixed for this mount; `onTurnEnd` runs after every reply. */
        mount(el, { scope = null, focus = null, onTurnEnd = null } = {}) {
            const surface = findAssistantSurface(surfaces());
            let bundle = null;
            let destroyed = false;

            const ready = (async () => {
                if (!surface) throw refusal(ASSISTANT_UNAVAILABLE);
                // without a scope the embed would read and write the overlay's own chats
                if (!scope?.provider || !scope.ref || typeof scope.ref !== 'object') throw refusal(ASSISTANT_NO_SCOPE);
                if (!(await allowed(surface))) throw refusal(ASSISTANT_UNLICENSED);
                const loaded = await load(surface);
                if (destroyed) return;
                bundle = loaded;
                bundle.mountSurface(surface.id, el, buildCtx(surface, { scope, focus, onTurnEnd }));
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
