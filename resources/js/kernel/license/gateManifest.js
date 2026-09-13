import { license } from './client.js';

/**
 * Gerbang lisensi per-paket dari blok `license` di manifest-nya.
 *
 * Tinggal di modul sendiri karena ada DUA titik mount yang wajib memakai aturan
 * yang persis sama: window (Window.svelte) dan kartu pesan (desktop/cardLoader.js).
 * Kartu mount di dalam window paket LAIN, jadi gerbang yang cuma hidup di
 * Window.svelte akan dilewatinya tanpa jejak.
 *
 * @returns {Promise<object|null>} null = lolos (termasuk manifest tanpa `license`);
 *                                 decision = harus digerbang.
 */
export async function gateOrNull(licenseManifest) {
    if (!licenseManifest?.required) return null;
    if (!licenseManifest.product_id) {
        // `required: true` tanpa `product_id` tak bisa digerbangkan dan tak boleh lolos
        // diam-diam — salah ketik field di manifest jadi pembuka gerbang gratis.
        console.warn('[license] manifest menuntut lisensi tapi tak menyebut product_id — paket ditolak.');
        return { product_id: null, status: 'absent', allowed: false, reason_code: 'manifest-tanpa-product-id', trial: null };
    }
    const decision = await license.require(licenseManifest.product_id);
    return decision.allowed ? null : decision;
}
