<?php

namespace App\Contracts;

/**
 * Kontrak core untuk menanyakan "permukaan apa saja yang terpasang di desktop
 * ini" (slug plugin & widget) tanpa core perlu meng-`use` satu pun kelas di
 * `App\Plugins\*`.
 *
 * Ada karena `App\Licensing\Runtime\GateReadiness` perlu menghitung dampak
 * pengarmiran gerbang core — berapa permukaan yang akan tertutup — sementara
 * mesin lisensi WAJIB tetap bisa jalan tanpa kode plugin ter-load
 * (`LicenseLifecycleTest::test_fold_produk_dlabsos_core_jalan_tanpa_kode_plugin_dmarket_ter_load`
 * menjaga arah dependensi ini di level kode sumber, bukan sekadar niat).
 *
 * Pola identik `ProjectDomainResolver`: interface di core, implementasi
 * konkret di `App\Support`, di-bind lewat container.
 */
interface InstalledSurfaces
{
    /** @return string[] slug plugin terpasang */
    public function pluginSlugs(): array;

    /** @return string[] slug widget terpasang */
    public function widgetSlugs(): array;
}
