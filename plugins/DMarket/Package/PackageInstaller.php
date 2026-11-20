<?php

namespace App\Plugins\DMarket\Package;

use App\Support\PluginPackager;
use RuntimeException;

/** Installs verified artifacts through `PluginPackager::import()`, the single install path. */
final class PackageInstaller
{
    public function __construct(
        private readonly PluginPackager $packager,
        private readonly ArtifactVerifier $verifier,
    ) {}

    /**
     * @param  string  $zipPath  artifact bytes path (from `ArtifactFetcher::fetch()`)
     * @return array{slug: string, name: string, daemon: bool, version: ?string, type: string}
     */
    public function install(PackageRelease $release, string $zipPath): array
    {
        // re-verify: the file can change between verification and install
        $result = $this->verifier->verify(
            $release,
            $zipPath,
            PackagePlatform::current(),
            (string) config('workspace.kernel_version'),
        );

        if (! $result->valid) {
            throw new RuntimeException("Artifact failed verification, install aborted: {$result->reason}");
        }

        $isWidget = $release->artifactFormat === PackageRelease::FORMAT_WIDGET_ZIP;
        $kernelVersion = config('workspace.kernel_version');

        $imported = $isWidget
            ? $this->packager->import($zipPath, base_path('widgets'), force: true, requireBackend: false, kernelVersion: $kernelVersion)
            : $this->packager->import($zipPath, base_path('plugins'), force: true, requireBackend: true, kernelVersion: $kernelVersion);

        return [...$imported, 'type' => $isWidget ? 'widget' : 'plugin'];
    }
}
