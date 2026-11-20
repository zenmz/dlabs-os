<?php

namespace App\Support;

use FilesystemIterator;
use RecursiveCallbackFilterIterator;
use RecursiveDirectoryIterator;
use RecursiveIteratorIterator;
use RuntimeException;
use ZipArchive;

/** Packs/unpacks a package (dock plugin or widget) as a .zip; the legacy layout (backend/{Name}/ + frontend/ + daemon/) is still accepted on import. */
class PluginPackager
{
    /** Never packed: `.git` above all, since a package folder is a clone of its own repo and would leak internal history. */
    private const TAK_IKUT_DIBUNGKUS = ['.git', 'node_modules', '.DS_Store'];

    /** Pack a package folder as is; build artifacts stay out (daemon binaries/venv live in storage/daemons/ and are rebuilt on install). */
    public function export(string $packageDir, string $outputZipPath): void
    {
        if (! is_file($packageDir.'/manifest.json')) {
            throw new RuntimeException("Not a package folder (manifest.json missing): {$packageDir}");
        }

        $zip = new ZipArchive;

        if ($zip->open($outputZipPath, ZipArchive::CREATE | ZipArchive::OVERWRITE) !== true) {
            throw new RuntimeException("Cannot create zip file at {$outputZipPath}");
        }

        $this->addDirectory($zip, $packageDir, '');

        $zip->close();
    }

    /**
     * @param  bool  $requireBackend  true (plugin): the package must declare its folder name.
     * @param  string|null  $kernelVersion  installed kernel version, checked against compat.min_kernel/max_kernel.
     * @return array{slug: string, name: string, daemon: bool, version: ?string}
     */
    public function import(string $zipPath, string $packagesDir, bool $force = false, bool $requireBackend = true, ?string $kernelVersion = null): array
    {
        $zip = new ZipArchive;

        if ($zip->open($zipPath) !== true) {
            throw new RuntimeException("Cannot open zip file {$zipPath}");
        }

        $manifestJson = $zip->getFromName('manifest.json');

        if ($manifestJson === false) {
            $zip->close();
            throw new RuntimeException('manifest.json not found in the zip: not a valid plugin package.');
        }

        $manifest = json_decode($manifestJson, true);

        if (! is_array($manifest) || ! isset($manifest['slug'])) {
            $zip->close();
            throw new RuntimeException('manifest.json is invalid (missing "slug" field).');
        }

        // Reject before copying any file when the package needs a newer kernel; no compat = always compatible.
        $minKernel = $manifest['compat']['min_kernel'] ?? null;
        if ($kernelVersion !== null && $minKernel !== null && version_compare($kernelVersion, (string) $minKernel, '<')) {
            $zip->close();
            throw new RuntimeException("Package \"{$manifest['slug']}\" needs kernel >= {$minKernel}, installed {$kernelVersion}. Update the kernel first.");
        }

        // The upper bound is enforced too: better rejected here than failing halfway at runtime.
        $maxKernel = $manifest['compat']['max_kernel'] ?? null;
        if ($kernelVersion !== null && $maxKernel !== null && version_compare($kernelVersion, (string) $maxKernel, '>')) {
            $zip->close();
            throw new RuntimeException("Package \"{$manifest['slug']}\" only supports kernel <= {$maxKernel}, installed {$kernelVersion}.");
        }

        // Dangerous entries are rejected before extraction; see assertSafeEntries().
        $this->assertSafeEntries($zip);

        $legacyBackendName = $this->findBackendFolderName($zip);
        $folderName = $manifest['backend'] ?? $legacyBackendName;

        if ($requireBackend && ! $folderName) {
            $zip->close();
            throw new RuntimeException('Package does not declare its folder name: manifest.backend is empty and the zip has no backend/{Name} folder.');
        }

        $folderName ??= $this->studly($manifest['slug']);
        $this->assertSafeFolderName((string) $folderName, (string) $manifest['slug'], $zip);
        $target = $packagesDir.'/'.$folderName;

        if (! $force && is_dir($target)) {
            $zip->close();
            throw new RuntimeException("Package \"{$manifest['slug']}\" is already installed. Use --force to overwrite.");
        }

        $tmpDir = sys_get_temp_dir().'/plugin-import-'.uniqid();
        mkdir($tmpDir, 0755, true);
        $zip->extractTo($tmpDir);
        $zip->close();

        // The legacy layout is flattened in tmp first, so the rest only knows one shape.
        if ($legacyBackendName !== null) {
            $this->flattenLegacyLayout($tmpDir, $legacyBackendName, $manifest['slug']);
        }

        if (! is_dir($tmpDir.'/frontend')) {
            $this->removeDirectory($tmpDir);
            throw new RuntimeException('Package contents incomplete: frontend is missing from the zip.');
        }

        $hasDaemon = is_dir($tmpDir.'/daemon');

        // Transactional install: back up the old package first so a failure (disk full, bad zip) never loses it.
        $backup = null;
        $tersentuh = false;

        try {
            if (is_dir($target)) {
                $backup = $target.'.bak-'.uniqid();
                if (! @rename($target, $backup)) {
                    $backup = null;
                    throw new RuntimeException("Failed to back up the installed version: {$target}");
                }
            }

            if (! is_dir($packagesDir) && ! mkdir($packagesDir, 0755, true) && ! is_dir($packagesDir)) {
                throw new RuntimeException("Failed to prepare the target directory: {$packagesDir}");
            }

            // rename() is atomic within one filesystem; across filesystems fall back to copy-then-delete.
            $tersentuh = true;
            if (! @rename($tmpDir, $target)) {
                $this->copyDirectory($tmpDir, $target);
                $this->removeDirectory($tmpDir);
            }
        } catch (\Throwable $e) {
            // Clean only a target we actually wrote; failing before the backup leaves the old package in place.
            if ($tersentuh) {
                $this->removeDirectory($target);
            }
            if ($backup !== null) {
                rename($backup, $target);
            }
            $this->removeDirectory($tmpDir);

            throw new RuntimeException("Install \"{$manifest['slug']}\" cancelled, previous version restored: ".$e->getMessage(), 0, $e);
        }

        // Success: the backup is only dropped now.
        if ($backup !== null) {
            $this->removeDirectory($backup);
        }

        $this->removeDirectory($tmpDir);

        return [
            'slug' => $manifest['slug'],
            'name' => $manifest['name'] ?? $manifest['slug'],
            'daemon' => $hasDaemon,
            'version' => $manifest['version'] ?? null,
        ];
    }

    /** Remove an installed package folder; migration rollback is the caller's job and must run BEFORE this (down() files go too). */
    public function remove(string $packageDir): bool
    {
        if (! is_dir($packageDir)) {
            return false;
        }

        $this->removeDirectory($packageDir);

        return true;
    }

    /** Flatten the legacy layout: backend/{Name}/* moves to the root and daemon/ moves under daemon/{slug}/. */
    private function flattenLegacyLayout(string $tmpDir, string $backendName, string $slug): void
    {
        $backendDir = $tmpDir.'/backend/'.$backendName;

        foreach (scandir($backendDir) ?: [] as $entry) {
            if ($entry === '.' || $entry === '..') {
                continue;
            }
            rename($backendDir.'/'.$entry, $tmpDir.'/'.$entry);
        }

        $this->removeDirectory($tmpDir.'/backend');

        if (is_dir($tmpDir.'/daemon')) {
            $staging = $tmpDir.'/daemon-'.uniqid();
            rename($tmpDir.'/daemon', $staging);
            mkdir($tmpDir.'/daemon', 0755, true);
            rename($staging, $tmpDir.'/daemon/'.$slug);
        }
    }

    private function studly(string $slug): string
    {
        return str_replace(' ', '', ucwords(str_replace(['-', '_'], ' ', $slug)));
    }

    /** `manifest.backend` is sender-controlled and assertSafeEntries() only checks zip entry names; bind the folder to the slug (PSR-4 derives from it). */
    private function assertSafeFolderName(string $folderName, string $slug, ZipArchive $zip): void
    {
        $sah = preg_match('/^[A-Za-z][A-Za-z0-9]*$/', $folderName) === 1
            && strtolower($folderName) === strtolower(str_replace(['-', '_'], '', $slug));

        if (! $sah) {
            $zip->close();
            throw new RuntimeException("Package folder name \"{$folderName}\" is invalid for slug \"{$slug}\": rejected.");
        }
    }

    /** Reject zip entries that could write outside the extraction dir; ZipArchive::extractTo() does not refuse symlinks, so this fails closed. */
    private function assertSafeEntries(ZipArchive $zip): void
    {
        for ($i = 0; $i < $zip->numFiles; $i++) {
            $stat = $zip->statIndex($i);
            $name = (string) ($stat['name'] ?? '');

            if ($name === '') {
                throw new RuntimeException('Zip contains an entry with no name: rejected.');
            }

            if (str_starts_with($name, '/') || preg_match('#^[a-zA-Z]:[\\\\/]#', $name)) {
                throw new RuntimeException("Zip contains an absolute path ({$name}): rejected.");
            }

            if (str_contains($name, '\\') || in_array('..', explode('/', $name), true)) {
                throw new RuntimeException("Zip contains path traversal ({$name}): rejected.");
            }

            // Symlink: S_IFLNK bit in the unix external attributes (shifted 16 bits).
            $attr = ($zip->getExternalAttributesIndex($i, $opsys, $attrs) && $opsys === ZipArchive::OPSYS_UNIX)
                ? ($attrs >> 16)
                : 0;

            if (($attr & 0xA000) === 0xA000) {
                throw new RuntimeException("Zip contains a symlink ({$name}): rejected, its target could point outside the package.");
            }
        }
    }

    private function findBackendFolderName(ZipArchive $zip): ?string
    {
        for ($i = 0; $i < $zip->numFiles; $i++) {
            $name = $zip->getNameIndex($i);

            if (preg_match('#^backend/([^/]+)/#', $name, $matches)) {
                return $matches[1];
            }
        }

        return null;
    }

    private function addDirectory(ZipArchive $zip, string $sourceDir, string $zipPrefix): void
    {
        $sourceDir = rtrim($sourceDir, '/'.DIRECTORY_SEPARATOR);
        $iterator = new RecursiveIteratorIterator(
            new RecursiveCallbackFilterIterator(
                new RecursiveDirectoryIterator($sourceDir, FilesystemIterator::SKIP_DOTS),
                fn ($item) => ! in_array($item->getFilename(), self::TAK_IKUT_DIBUNGKUS, true),
            ),
            RecursiveIteratorIterator::SELF_FIRST,
        );

        foreach ($iterator as $item) {
            // ZIP requires '/' as separator while getPathname() gives '\' on Windows; a backslash entry would be one odd name that fails to install anywhere.
            $inside = strtr(substr($item->getPathname(), strlen($sourceDir) + 1), [DIRECTORY_SEPARATOR => '/']);
            // Empty prefix = contents sit at the zip root; prepending '/' would make an absolute entry.
            $relative = $zipPrefix === '' ? $inside : $zipPrefix.'/'.$inside;

            if ($item->isDir()) {
                $zip->addEmptyDir($relative);
            } else {
                $zip->addFile($item->getPathname(), $relative);
            }
        }
    }

    private function copyDirectory(string $source, string $destination): void
    {
        if (! is_dir($source)) {
            throw new RuntimeException("Source not found: {$source}");
        }

        mkdir($destination, 0755, true);

        $iterator = new RecursiveIteratorIterator(
            new RecursiveDirectoryIterator($source, FilesystemIterator::SKIP_DOTS),
            RecursiveIteratorIterator::SELF_FIRST,
        );

        foreach ($iterator as $item) {
            $target = $destination.'/'.substr($item->getPathname(), strlen($source) + 1);

            if ($item->isDir()) {
                mkdir($target, 0755, true);
            } else {
                copy($item->getPathname(), $target);
            }
        }
    }

    private function removeDirectory(string $dir): void
    {
        if (! is_dir($dir)) {
            return;
        }

        $iterator = new RecursiveIteratorIterator(
            new RecursiveDirectoryIterator($dir, FilesystemIterator::SKIP_DOTS),
            RecursiveIteratorIterator::CHILD_FIRST,
        );

        foreach ($iterator as $item) {
            $item->isDir() ? rmdir($item->getPathname()) : unlink($item->getPathname());
        }

        rmdir($dir);
    }
}
