// Helpers for identifying protected system packages by manifest role.

// The kernel names no package: the System window is the lowest-slug protected plugin declaring the system-settings role.
// A built-in package declares `"role": "system-settings"` in its manifest; the kernel never names it.
export const SYSTEM_SETTINGS_ROLE = 'system-settings';
export const findSystemPackage = (manifests) =>
    (Array.isArray(manifests) ? manifests : [])
        .filter((m) => m?.protected === true && m.role === SYSTEM_SETTINGS_ROLE && typeof m.slug === 'string')
        .sort((a, b) => (a.slug < b.slug ? -1 : a.slug > b.slug ? 1 : 0))[0] ?? null;
