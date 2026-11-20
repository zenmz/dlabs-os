// Args channel for ALREADY-live windows: a new window reads ctx.args on mount, an existing one receives via ctx.window.onArgs.
import { safeCall, warn } from './log.js';

function deepFreeze(value) {
    if (value && typeof value === 'object' && !Object.isFrozen(value)) {
        Object.freeze(value);
        for (const key of Object.keys(value)) deepFreeze(value[key]);
    }
    return value;
}

// A $state proxy passes here: its prototype is still Object.prototype / Array.
function isPlainContainer(value) {
    if (Array.isArray(value)) return true;
    if (!value || typeof value !== 'object') return false;
    const proto = Object.getPrototypeOf(value);
    return proto === Object.prototype || proto === null;
}

/** Frozen copy of the caller's args; `undefined` = rejected (not a plain object/array, or not serialisable) without throwing. */
export function cloneWindowArgs(args) {
    if (args === undefined || args === null) return args;
    if (!isPlainContainer(args)) {
        warn('windowArgs', 'args window harus objek polos atau array, diabaikan', args);
        return undefined;
    }
    let copy;
    try {
        copy = structuredClone(args);
    } catch {
        // Proxies ($state) and functions are rejected by structuredClone; the JSON shape matches what is stored on persist.
        try {
            copy = JSON.parse(JSON.stringify(args));
        } catch (error) {
            warn('windowArgs', 'args window tak bisa diserialisasi, diabaikan', error);
            return undefined;
        }
    }
    return deepFreeze(copy);
}

/** Args from a saved layout (localStorage/server) — already JSON-parsed, only needs filtering and freezing. */
export function restoredWindowArgs(value) {
    return isPlainContainer(value) ? deepFreeze(value) : null;
}

export function createWindowArgsChannel() {
    const listeners = new Map();

    return {
        /** @returns {() => void} unsubscribe */
        subscribe(windowId, callback) {
            if (typeof callback !== 'function') return () => {};
            let set = listeners.get(windowId);
            if (!set) listeners.set(windowId, (set = new Set()));
            set.add(callback);
            return () => {
                set.delete(callback);
                if (set.size === 0 && listeners.get(windowId) === set) listeners.delete(windowId);
            };
        },

        // No dedup: the same args sent again mean "open again", which is the receiver's decision.
        deliver(windowId, args) {
            for (const callback of [...(listeners.get(windowId) ?? [])]) safeCall('windowArgs', callback, args);
        },

        clear(windowId) {
            listeners.delete(windowId);
        },

        count(windowId) {
            return listeners.get(windowId)?.size ?? 0;
        },
    };
}
