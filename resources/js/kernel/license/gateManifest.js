import { license } from './client.js';

/** Per-package license gate from the manifest `license` block; returns null to pass (including no `license`), or the gating decision. */
export async function gateOrNull(licenseManifest) {
    if (!licenseManifest?.required) return null;
    if (!licenseManifest.product_id) {
        // `required: true` without `product_id` cannot be gated and must not pass silently (a manifest typo would open the gate for free).
        console.warn('[license] manifest requires a license but names no product_id — package rejected.');
        return { product_id: null, status: 'absent', allowed: false, reason_code: 'manifest-tanpa-product-id', trial: null };
    }
    const decision = await license.require(licenseManifest.product_id);
    return decision.allowed ? null : decision;
}
