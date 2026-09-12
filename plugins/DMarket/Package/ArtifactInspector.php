<?php

namespace App\Plugins\DMarket\Package;

use RuntimeException;
use ZipArchive;

/**
 * Pembacaan fakta dari BYTE artifact (zip) — sha256, ukuran, dan `manifest.json`
 * di dalamnya beserta hash-nya.
 *
 * Ini CORE dan sengaja dipakai bersama dua sisi: penerbit menghitung
 * `artifact_hash`/`manifest_hash` yang ditandatangani (`ArtifactStore` di
 * paket DMarketIssuance), penerima menghitung ulang angka yang sama untuk
 * dibandingkan (`ArtifactVerifier`). Kalau dua sisi punya implementasi sendiri,
 * beda cara baca sekecil apa pun akan tampak sebagai "signature tidak cocok"
 * yang tak mungkin ditelusuri.
 *
 * Murni pembacaan: TIDAK memutuskan apa pun sah/tidak — itu `ArtifactVerifier`.
 */
final class ArtifactInspector
{
    /**
     * @return array{artifact_hash: string, artifact_size: int, manifest_hash: string, manifest: array}
     *
     * @throws RuntimeException kalau file tak terbaca / bukan zip / tanpa manifest valid
     */
    public function inspect(string $zipPath): array
    {
        if (! is_file($zipPath)) {
            throw new RuntimeException("Artifact tidak ditemukan: {$zipPath}");
        }

        $hash = hash_file('sha256', $zipPath);
        if ($hash === false) {
            throw new RuntimeException('Gagal menghitung sha256 artifact.');
        }

        $size = filesize($zipPath);
        if ($size === false || $size <= 0) {
            throw new RuntimeException('Artifact kosong atau ukurannya tak terbaca.');
        }

        $manifest = $this->readManifest($zipPath);

        return [
            'artifact_hash' => $hash,
            'artifact_size' => (int) $size,
            'manifest_hash' => hash('sha256', $manifest['raw']),
            'manifest' => $manifest['parsed'],
        ];
    }

    /**
     * Baca `manifest.json` di root zip — sekaligus validasi bahwa ini memang paket
     * DLabsOS (paritas `PluginPackager::import()`).
     *
     * @return array{raw: string, parsed: array}
     */
    public function readManifest(string $zipPath): array
    {
        $zip = new ZipArchive;
        if ($zip->open($zipPath) !== true) {
            throw new RuntimeException('Artifact bukan file zip yang bisa dibuka.');
        }

        $raw = $zip->getFromName('manifest.json');
        $zip->close();

        if ($raw === false) {
            throw new RuntimeException('manifest.json tidak ditemukan di dalam zip — bukan paket plugin/widget DLabsOS yang valid.');
        }

        $parsed = json_decode($raw, true);
        if (! is_array($parsed) || ! isset($parsed['slug'])) {
            throw new RuntimeException('manifest.json tidak valid (field "slug" tidak ada).');
        }

        return ['raw' => $raw, 'parsed' => $parsed];
    }
}
