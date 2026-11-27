// SdkVersionMirrorTest and CapabilitiesTest keep these equal to config('workspace.sdk_version') and App\Sdk\Capabilities.
export const SDK_VERSION = '1.2.0';

export const CAPABILITIES = [
    'p2p.docs',
    'p2p.files',
    'p2p.signal',
    'p2p.events',
    'p2p.contacts',
    'p2p.contacts.write',
    'p2p.admin',
    'windows.observe',
    'cards.read',
    'appearance.write',
    'keyvault.sign',
    'notifications.manage',
    'notifications.send',
    'background',
    'agents.mesh',
];

export const LABELLED_CAPABILITIES = ['p2p.mailbox', 'p2p.feed'];

export class SdkCapabilityError extends Error {
    constructor(slug, capability) {
        super(`[${slug}] missing SDK capability "${capability}"; declare it in manifest.json "permissions".`);
        this.name = 'SdkCapabilityError';
        this.capability = capability;
    }
}

export function isKnownCapability(cap) {
    if (CAPABILITIES.includes(cap)) return true;
    const [base, label] = splitLabel(cap);
    return LABELLED_CAPABILITIES.includes(base) && /^[a-z0-9][a-z0-9-]*$/.test(label ?? '');
}

function splitLabel(cap) {
    const at = cap.indexOf(':');
    return at === -1 ? [cap, null] : [cap.slice(0, at), cap.slice(at + 1)];
}

/**
 * A manifest without "sdk" predates the SDK and keeps the full ctx, so `legacy` grants everything.
 * @returns {{ legacy: boolean, capabilities: string[], has(cap: string): boolean }}
 */
export function grantsFor(manifest) {
    const legacy = !manifest || typeof manifest.sdk !== 'string';
    const declared = legacy ? [] : (manifest.permissions ?? []).filter((c) => typeof c === 'string' && isKnownCapability(c));
    return {
        legacy,
        capabilities: Object.freeze([...declared]),
        has: (cap) => legacy || declared.includes(cap),
    };
}
