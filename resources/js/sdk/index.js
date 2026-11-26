// @dlabsos/sdk: the public package API. Everything a package needs from core arrives through `ctx`; this module only adds types and helpers. Reference: docs/00-reference/50-workspace/05-sdk.md.
export { SDK_VERSION, CAPABILITIES, LABELLED_CAPABILITIES, SdkCapabilityError, isKnownCapability } from '../kernel/sdk/capabilities.js';
export { ApiError, SDK_HTTP_BASE } from '../kernel/sdk/members.js';

/**
 * @typedef {'window'|'rail'|'overlay'|'embed'} SurfaceKind
 *
 * @typedef {object} Ctx
 * @property {{ version: string, legacy: boolean, capabilities: readonly string[], has(cap: string): boolean }} sdk
 * @property {{ slug: string, kind: SurfaceKind, windowId: string|null, surfaceId: string|null }} identity
 * @property {*} args
 * @property {(key: string, params?: object) => string} t
 * @property {{ locale: import('svelte/store').Readable<string>, availableLocales: import('svelte/store').Readable<string[]>, setLocale(code: string): Promise<void> }} i18n
 * @property {{ base: string|null, fetch(path: string, init?: RequestInit): Promise<Response>, json(path: string, init?: object): Promise<*>, sdk(path: string, init?: object): Promise<*> }} api
 * @property {{ confirm?: Function, dialog?: Function, toast: Function, pip?: Function }} ui
 * @property {object|null} window
 * @property {(o: { pluginSlug: string, args?: *, instanceKey?: string }) => void} openWindow
 * @property {(intent: { slug: string, args?: * }) => boolean} openIntent
 * @property {(intent: { slug: string }) => Promise<boolean>} canOpenIntent
 * @property {import('svelte/store').Readable<'light'|'dark'>} theme
 * @property {object} p2p
 * @property {object} license
 * @property {{ get(key: string, fallback?: *): *, set(key: string, value: *): void, remove(key: string): void, keys(): string[] }} storage
 * @property {object} [assistant]
 * @property {string|null} apiBase  deprecated alias of api.base
 * @property {string} [windowId]  deprecated alias of identity.windowId
 */

/** True when the package was granted `cap` in manifest.json "permissions" (always true in legacy mode). */
export function hasCapability(ctx, cap) {
    return !!ctx?.sdk?.has(cap);
}
