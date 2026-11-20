<?php

namespace App\Plugins\DChat\Jobs;

use App\Jobs\RebuildAssetsJob;
use App\Plugins\DChat\Models\PackageJob;
use App\Plugins\DChat\Support\DChatException;
use App\Plugins\DChat\Support\DChatMailbox;
use App\Plugins\DChat\Support\NodeCapabilities;
use App\Plugins\DChat\Support\PackageCatalog;
use App\Services\P2pService;
use App\Support\PluginPackager;
use App\Support\ProtectedPackage;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldBeUnique;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;
use Throwable;
use ZipArchive;

/**
 * Queued, not inline in the listener: it runs inside the `p2p:listen` SSE connection, and a blob pull
 * can take 30s per read, which would stall every other mailbox frame.
 */
class InstallPushedPackageJob implements ShouldBeUnique, ShouldQueue
{
    use Dispatchable, InteractsWithQueue, Queueable, SerializesModels;

    /** Enough for 64 MB over the slow path plus the trailing `npm run build`. */
    public int $timeout = 1200;

    public int $tries = 3;

    /** The sender may die right after notifying; back off rather than give up. */
    public array $backoff = [60, 300];

    /** Must exceed the worst-case job lifetime (3 × 1200 + 60 + 300), or a duplicate `install-request` queues a second install mid-run. */
    public int $uniqueFor = 4000;

    public function __construct(public string $jobId) {}

    public function uniqueId(): string
    {
        return $this->jobId;
    }

    public function handle(P2pService $p2p, PluginPackager $packager): void
    {
        $job = PackageJob::firstWhere('job_id', $this->jobId);

        if (! $job || $job->isSettled()) {
            return;
        }

        $job->forceFill(['state' => 'installing'])->save();

        try {
            $zipPath = $this->materialize($p2p, $job);
            $result = $this->import($packager, $job, $zipPath);

            $job->forceFill([
                'state' => 'done',
                'version' => $result['version'] ?? $job->version,
                'reason' => null,
            ])->save();

            $this->report($p2p, $job);

            // Rebuild runs AFTER the job is marked done and reported: it calls `octane:reload`, which can cut off this process.
            RebuildAssetsJob::enqueue("install {$job->type}:{$job->slug} (dari node lain)");
        } catch (Throwable $e) {
            $job->forceFill(['state' => 'failed', 'reason' => $e->getMessage()])->save();
            $this->report($p2p, $job);

            throw $e;
        }
    }

    /** Ensure the artifact bytes exist locally, then verify the hash before opening anything. */
    private function materialize(P2pService $p2p, PackageJob $job): string
    {
        if (! $p2p->blobHas($job->artifact_sha256)) {
            $pulled = $p2p->blobPull($job->peer_endpoint_id, $job->artifact_sha256, 300);

            if (! $pulled) {
                throw new DChatException('dchat::errors.sender_lacks_bytes');
            }
        }

        $path = $p2p->blobPath($job->artifact_sha256);

        // The kernel already verified sha256 on store; re-check because the file can change between "stored" and "opened".
        $actual = hash_file('sha256', $path);

        if (! is_string($actual) || ! hash_equals($job->artifact_sha256, $actual)) {
            throw new DChatException('dchat::errors.sha256_mismatch');
        }

        return $path;
    }

    /** @return array{slug: string, name: string, version: ?string} */
    private function import(PluginPackager $packager, PackageJob $job, string $zipPath): array
    {
        $manifest = $this->readManifest($zipPath);

        if (($manifest['slug'] ?? null) !== $job->slug) {
            throw new DChatException('dchat::errors.slug_mismatch');
        }

        // Read the INSTALLED manifest, not the one inside the zip: the sender controls the zip's
        // `protected` flag, so a `dchat`-slug package without it would pass a self-reading check.
        $terpasang = (new PackageCatalog)->find($job->type, $job->slug);

        if ($terpasang !== null && $terpasang['protected']) {
            throw new DChatException('dchat::errors.protected_package');
        }

        // An uninstalled package must not declare itself protected either: it could never be removed normally.
        if ($terpasang === null && ProtectedPackage::fromManifest($manifest)) {
            throw new DChatException('dchat::errors.protected_package');
        }

        $hasDaemon = isset($manifest['daemon']) || isset($manifest['daemons']);
        $kapabilitas = NodeCapabilities::current();

        if ($hasDaemon && ($kapabilitas['daemon_runner'] ?? false) !== true) {
            throw new DChatException('dchat::errors.daemon_no_runner_here');
        }

        // Checked here, not by the sender: this machine is the only one that knows for sure. A frontend package installed without `npm` has no bundle and opens an empty window.
        if (($kapabilitas['frontend_build'] ?? false) !== true && $this->zipHasFrontend($zipPath)) {
            throw new DChatException('dchat::errors.frontend_no_npm_here');
        }

        $isWidget = $job->type === 'widget';
        $kernelVersion = config('workspace.kernel_version');

        $imported = $isWidget
            ? $packager->import($zipPath, base_path('widgets'), force: true, requireBackend: false, kernelVersion: $kernelVersion)
            : $packager->import($zipPath, base_path('plugins'), force: true, requireBackend: true, kernelVersion: $kernelVersion);

        return [
            'slug' => (string) ($imported['slug'] ?? $job->slug),
            'name' => (string) ($imported['name'] ?? $job->name),
            'version' => $imported['version'] ?? ($manifest['version'] ?? null),
        ];
    }

    private function zipHasFrontend(string $zipPath): bool
    {
        $zip = new ZipArchive;

        if ($zip->open($zipPath) !== true) {
            return false;
        }

        try {
            for ($i = 0; $i < $zip->numFiles; $i++) {
                if (str_starts_with((string) ($zip->statIndex($i)['name'] ?? ''), 'frontend/')) {
                    return true;
                }
            }
        } finally {
            $zip->close();
        }

        return false;
    }

    /** @return array<string, mixed> */
    private function readManifest(string $zipPath): array
    {
        $zip = new ZipArchive;

        if ($zip->open($zipPath) !== true) {
            throw new DChatException('dchat::errors.zip_unreadable');
        }

        try {
            $raw = $zip->getFromName('manifest.json');
        } finally {
            $zip->close();
        }

        $manifest = is_string($raw) ? json_decode($raw, true) : null;

        if (! is_array($manifest)) {
            throw new DChatException('dchat::errors.manifest_missing');
        }

        return $manifest;
    }

    private function report(P2pService $p2p, PackageJob $job): void
    {
        try {
            $p2p->mailboxSend(
                $job->peer_endpoint_id,
                DChatMailbox::APP,
                DChatMailbox::TYPE_INSTALL_RESULT,
                DChatMailbox::installResultId($job->job_id, $job->state),
                [
                    'job_id' => $job->job_id,
                    'state' => $job->state,
                    'reason' => $job->reason,
                    'slug' => $job->slug,
                    'version' => $job->version,
                ],
            );
        } catch (Throwable) {
            // A failed report must not undo an install that already happened; the real state stays in `dchat_package_jobs`.
        }
    }
}
