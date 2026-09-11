<?php

namespace App\Support;

/**
 * Aturan tunggal untuk flag manifest `"protected": true` (plugin & widget).
 *
 * Sebelumnya satu-satunya larangan-copot yang nyata adalah cek hardcoded
 * `slug !== 'dsystem'` di `DSystemInventory` — sementara DMarket dkk sudah
 * membawa flag ini di manifest tanpa ada yang membacanya. Ditaruh di satu kelas
 * supaya plugin & widget tidak punya dua aturan yang mirip tapi bisa menyimpang.
 *
 * Paket protected = dikirim bersama core, gratis, dan jadi jalur pemulihan
 * (DMarket adalah tempat lisensi dibeli ulang — mencopotnya membuat sistem tak
 * bisa disembuhkan dari dalam). Lihat docs/10-planning/50-dmarket/05-design-invariants.md.
 */
class ProtectedPackage
{
    /** @param array<string, mixed>|null $manifest */
    public static function fromManifest(?array $manifest): bool
    {
        return ($manifest['protected'] ?? false) === true;
    }

    /** Baca manifest di path (boleh tak ada / rusak → dianggap tidak protected). */
    public static function fromManifestPath(?string $path): bool
    {
        if ($path === null || ! is_file($path)) {
            return false;
        }

        $manifest = json_decode((string) @file_get_contents($path), true);

        return is_array($manifest) && self::fromManifest($manifest);
    }

    /** Alasan yang ditampilkan ke pemakai — satu kalimat, sama di semua jalur copot. */
    public static function reason(string $slug): string
    {
        return "Paket \"{$slug}\" dilindungi (\"protected\": true di manifest): ia dikirim bersama core "
            .'dan dibutuhkan untuk memulihkan sistem, jadi tak bisa dicopot — termasuk dengan --force.';
    }
}
