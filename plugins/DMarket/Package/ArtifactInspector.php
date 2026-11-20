<?php

namespace App\Plugins\DMarket\Package;

use RuntimeException;
use ZipArchive;

/** Shared by issuer (`ArtifactStore`) and receiver (`ArtifactVerifier`) so both compute identical hashes. */
final class ArtifactInspector
{
    /**
     * @return array{artifact_hash: string, artifact_size: int, manifest_hash: string, manifest: array}
     *
     * @throws RuntimeException if the file is unreadable, not a zip, or lacks a valid manifest
     */
    public function inspect(string $zipPath): array
    {
        if (! is_file($zipPath)) {
            throw new RuntimeException("Artifact not found: {$zipPath}");
        }

        $hash = hash_file('sha256', $zipPath);
        if ($hash === false) {
            throw new RuntimeException('Failed to compute artifact sha256.');
        }

        $size = filesize($zipPath);
        if ($size === false || $size <= 0) {
            throw new RuntimeException('Artifact is empty or its size is unreadable.');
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
     * Reads `manifest.json` at the zip root (parity with `PluginPackager::import()`).
     *
     * @return array{raw: string, parsed: array}
     */
    public function readManifest(string $zipPath): array
    {
        $zip = new ZipArchive;
        if ($zip->open($zipPath) !== true) {
            throw new RuntimeException('Artifact is not a readable zip file.');
        }

        $raw = $zip->getFromName('manifest.json');
        $zip->close();

        if ($raw === false) {
            throw new RuntimeException('manifest.json not found in the zip — not a valid DLabsOS plugin/widget package.');
        }

        $parsed = json_decode($raw, true);
        if (! is_array($parsed) || ! isset($parsed['slug'])) {
            throw new RuntimeException('manifest.json is invalid (missing "slug" field).');
        }

        return ['raw' => $raw, 'parsed' => $parsed];
    }
}
