// Restricted shell: desktop state while the CORE license is inactive.
// The core must not lock the user out entirely; DMarket/DSystem/P2P are the tools used to recover. The core gate is deliberately not armed yet (`core_gate` defaults to false in config/licensing.php).
// The recovery surface list comes from the server (`recovery_surfaces` via `/api/licenses/status`) so the server computes arming impact from the same list.

/** Product representing the OS license itself. */
export const CORE_PRODUCT_ID = 'dlabsos-core';

let gatePromise = null;

/**
 * Server answer about the gate: `{ armed, recoverySurfaces }`.
 * If unanswerable (server down, broken response) we do NOT gate: a gate armed by a network fault would lock the user out when they most need to get in.
 */
function loadGate() {
    if (gatePromise) return gatePromise;

    gatePromise = fetch('/api/licenses/status', { credentials: 'same-origin' })
        .then((r) => (r.ok ? r.json() : null))
        .then((data) => ({
            armed: data?.core_gate === true && Array.isArray(data?.recovery_surfaces),
            recoverySurfaces: new Set(Array.isArray(data?.recovery_surfaces) ? data.recovery_surfaces : []),
        }))
        .catch(() => {
            // Do not cache the FAILURE: one boot blip would disable the core gate until reload. Fail-open applies to this request only.
            gatePromise = null;
            return { armed: false, recoverySurfaces: new Set() };
        });

    return gatePromise;
}

/**
 * Surfaces that stay open even when core is unlicensed: not the "free" list but what is needed to leave this state (buy/activate a license, mesh sync, bundle import, backup, diagnostics).
 * Plugin and widget slugs share one set; both pass through this gate (`Window.svelte`, `WidgetHost.svelte`).
 */
export async function isRecoverySurface(slug) {
    const { recoverySurfaces } = await loadGate();

    return recoverySurfaces.has(slug);
}

/** Whether the core gate is armed on this installation; the answer belongs to the SERVER since frontend constants can be edited via devtools. */
export async function isCoreGateArmed() {
    const { armed } = await loadGate();

    return armed;
}

/**
 * Desktop surface slugs (rail cards and overlay panels) to HIDE because the core gate is closed, instead of a LicenseGate per surface.
 * Windows still show LicenseGate (`Window.svelte`) because the user opens them. `isCoreAllowed` is injected so this module stays free of the license client and testable without DOM.
 * @param {string[]} slugs
 * @param {() => Promise<boolean>} isCoreAllowed
 * @returns {Promise<Set<string>>}
 */
export async function surfacesBlockedByCoreGate(slugs, isCoreAllowed) {
    if (!(await isCoreGateArmed())) return new Set();
    if (await isCoreAllowed()) return new Set();

    const { recoverySurfaces } = await loadGate();

    return new Set(slugs.filter((slug) => !recoverySurfaces.has(slug)));
}

/** Test only: drop the cached answer. */
export function resetCoreGateCache() {
    gatePromise = null;
}
