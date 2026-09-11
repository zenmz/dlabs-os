<?php

namespace App\Support;

use App\Licensing\Package\ArtifactVerifier;
use App\Licensing\Package\PackagePlatform;
use App\Licensing\Package\PackageRelease;
use RuntimeException;

/**
 * Pasang artifact yang SUDAH terverifikasi ke instalasi ini.
 *
 * Sengaja tipis: pemasangannya sendiri memakai `PluginPackager::import()` yang
 * dipakai `plugin:install`/`widget:install`/DSystem — jalur install DLabsOS tetap
 * SATU, jadi perbaikan keamanan di sana (staging+rollback, guard traversal/symlink,
 * batas kernel) otomatis berlaku untuk paket yang datang dari DMarket, dan tak ada
 * jalur kedua yang aturannya bisa menyimpang.
 *
 * Tinggal di `app/Support/` dan BUKAN di `app/Licensing/Package/` karena ia
 * menyentuh `App\Support\PluginPackager`: core licensing wajib bisa memverifikasi
 * entitlement tanpa satu pun kode plugin ter-load (dikunci
 * `LicenseLifecycleTest::test_fold_produk_dlabsos_core_jalan_tanpa_kode_plugin_dmarket_ter_load`).
 * Memasang paket memang bukan urusan verifier lisensi.
 *
 * Kelas ini hanya menambahkan yang khas DMarket: menolak memasang byte yang belum
 * lolos `ArtifactVerifier`, dan menerjemahkan `artifact_format` jadi argumen import
 * yang benar.
 */
final class PackageInstaller
{
    public function __construct(
        private readonly PluginPackager $packager,
        private readonly ArtifactVerifier $verifier,
    ) {}

    /**
     * @param  string  $zipPath  path byte artifact (hasil `ArtifactFetcher::fetch()`)
     * @return array{slug: string, name: string, daemon: bool, version: ?string, type: string}
     */
    public function install(PackageRelease $release, string $zipPath): array
    {
        // Verifikasi ulang tepat sebelum menyentuh filesystem. Terlihat mubazir kalau
        // pemanggilnya baru saja memverifikasi — tapi jeda antara "terverifikasi" dan
        // "dipasang" adalah jendela di mana file bisa berubah, dan biayanya cuma satu
        // hash. Fail-closed lebih murah daripada memasang byte yang salah.
        $result = $this->verifier->verify(
            $release,
            $zipPath,
            PackagePlatform::current(),
            (string) config('workspace.kernel_version'),
        );

        if (! $result->valid) {
            throw new RuntimeException("Artifact ditolak verifikasi, install dibatalkan: {$result->reason}");
        }

        $isWidget = $release->artifactFormat === PackageRelease::FORMAT_WIDGET_ZIP;
        $kernelVersion = config('workspace.kernel_version');

        $imported = $isWidget
            ? $this->packager->import($zipPath, base_path('widgets'), force: true, requireBackend: false, kernelVersion: $kernelVersion)
            : $this->packager->import($zipPath, base_path('plugins'), force: true, requireBackend: true, kernelVersion: $kernelVersion);

        return [...$imported, 'type' => $isWidget ? 'widget' : 'plugin'];
    }
}
