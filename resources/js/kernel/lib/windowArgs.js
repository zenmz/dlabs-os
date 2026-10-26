// Saluran args untuk window yang SUDAH hidup: window baru membaca ctx.args saat mount, yang lama menerima lewat ctx.window.onArgs.
import { safeCall, warn } from './log.js';

function deepFreeze(value) {
    if (value && typeof value === 'object' && !Object.isFrozen(value)) {
        Object.freeze(value);
        for (const key of Object.keys(value)) deepFreeze(value[key]);
    }
    return value;
}

// $state proxy lolos di sini: prototipenya tetap Object.prototype / Array.
function isPlainContainer(value) {
    if (Array.isArray(value)) return true;
    if (!value || typeof value !== 'object') return false;
    const proto = Object.getPrototypeOf(value);
    return proto === Object.prototype || proto === null;
}

/** Salinan beku args pemanggil; `undefined` = ditolak (bukan objek polos/array, atau tak bisa diserialisasi) tanpa melempar. */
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
        // Proxy ($state) dan fungsi ditolak structuredClone; bentuk JSON sama dengan yang tersimpan saat persist.
        try {
            copy = JSON.parse(JSON.stringify(args));
        } catch (error) {
            warn('windowArgs', 'args window tak bisa diserialisasi, diabaikan', error);
            return undefined;
        }
    }
    return deepFreeze(copy);
}

/** Args dari layout tersimpan (localStorage/server) — sudah hasil parse JSON, cukup disaring & dibekukan. */
export function restoredWindowArgs(value) {
    return isPlainContainer(value) ? deepFreeze(value) : null;
}

export function createWindowArgsChannel() {
    const listeners = new Map();

    return {
        /** @returns {() => void} pelepas langganan */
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

        // Tanpa dedup: args yang sama dikirim lagi berarti "buka lagi", dan itu keputusan penerimanya.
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
