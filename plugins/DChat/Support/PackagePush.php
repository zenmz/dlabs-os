<?php

namespace App\Plugins\DChat\Support;

use App\Plugins\DChat\Models\PackageJob;
use App\Services\P2pService;
use App\Support\PluginPackager;
use Illuminate\Support\Carbon;
use Illuminate\Support\Str;
use Throwable;

/**
 * Offer an installed package to another node, then push its bytes through the kernel blob store once accepted.
 *
 * Two phases: `POST /blobs` writes locally then streams to the peer, and pinned blobs are immune to TTL/LRU,
 * so the zip waits on disk (`storage/app/dchat/offers/`) until the receiver presses Install.
 * Bytes never go through the mailbox: its envelope is capped at 2 MiB, the kernel blob at 64 MB.
 */
final class PackagePush
{
    /** Kernel ceiling (`MAX_BLOB`, daemons/p2p/src/blob.rs), no resume. */
    public const MAX_ARTIFACT_BYTES = 64 * 1024 * 1024;

    public function __construct(
        private readonly P2pService $p2p,
        private readonly PluginPackager $packager,
        private readonly PackageCatalog $catalog,
    ) {}

    /** Phase 1: package, store on own disk, offer the metadata. */
    public function offer(string $endpointId, string $type, string $slug): PackageJob
    {
        $item = $this->catalog->find($type, $slug);

        if (! $item) {
            throw new DChatException('dchat::errors.package_not_installed', ['type' => $type, 'slug' => $slug]);
        }

        if ($item['protected']) {
            throw new DChatException('dchat::errors.protected_package');
        }

        $zipPath = $this->export($item);
        $size = (int) filesize($zipPath);

        if ($size > self::MAX_ARTIFACT_BYTES) {
            @unlink($zipPath);

            throw new DChatException('dchat::errors.artifact_too_large', [
                'size' => number_format($size / 1048576, 1),
            ]);
        }

        $sha256 = hash_file('sha256', $zipPath);
        $jobId = (string) Str::ulid();

        $job = PackageJob::create([
            'job_id' => $jobId,
            'direction' => PackageJob::DIRECTION_OUTBOUND,
            'peer_endpoint_id' => $endpointId,
            'slug' => $item['slug'],
            'type' => $item['type'],
            'name' => $item['name'],
            'version' => $item['version'],
            'artifact_sha256' => $sha256,
            'artifact_path' => $zipPath,
            'size' => $size,
            'state' => PackageJob::STATE_OFFERED,
            'offer_expires_at' => Carbon::now()->addDays(PackageJob::OFFER_TTL_DAYS),
        ]);

        try {
            $this->p2p->mailboxSend(
                $endpointId,
                DChatMailbox::APP,
                DChatMailbox::TYPE_INSTALL_REQUEST,
                DChatMailbox::installRequestId($jobId),
                [
                    'job_id' => $jobId,
                    'slug' => $item['slug'],
                    'type' => $item['type'],
                    'name' => $item['name'],
                    'version' => $item['version'],
                    'sha256' => $sha256,
                    'size' => $size,
                    'has_daemon' => $item['has_daemon'],
                ],
            );
        } catch (Throwable $e) {
            $this->fail($job, $e->getMessage());

            throw $e;
        }

        return $job;
    }

    /** Phase 2: receiver pressed Install; push the bytes, then signal they may be pulled. Pin here, not at offer time. */
    public function deliver(PackageJob $job): void
    {
        $path = (string) $job->artifact_path;

        if ($path === '' || ! is_file($path)) {
            $this->fail($job, __('dchat::errors.artifact_gone'));

            return;
        }

        try {
            $sent = $this->p2p->blobSend($job->peer_endpoint_id, $path, $job->slug.'.zip', 'application/zip');
        } catch (Throwable $e) {
            $this->fail($job, $e->getMessage());

            throw $e;
        }

        $blobId = is_string($sent['id'] ?? null) ? $sent['id'] : '';

        if ($blobId !== '' && ! hash_equals($job->artifact_sha256, $blobId)) {
            $this->fail($job, __('dchat::errors.blob_id_mismatch_short'));

            throw new DChatException('dchat::errors.blob_id_mismatch', ['actual' => $blobId, 'expected' => $job->artifact_sha256]);
        }

        $this->p2p->blobPin($job->artifact_sha256);

        $job->forceFill(['state' => PackageJob::STATE_SENT])->save();

        $this->p2p->mailboxSend(
            $job->peer_endpoint_id,
            DChatMailbox::APP,
            DChatMailbox::TYPE_INSTALL_READY,
            DChatMailbox::installReadyId($job->job_id),
            ['job_id' => $job->job_id, 'sha256' => $job->artifact_sha256],
        );
    }

    /** Offer that fell through: artifact is deleted now, not left to a sweeper. */
    public function settle(PackageJob $job, string $state, ?string $reason = null): void
    {
        if ($job->artifact_path && is_file($job->artifact_path)) {
            @unlink($job->artifact_path);
        }

        $job->forceFill([
            'state' => $state,
            'reason' => $reason,
            'artifact_path' => null,
            'decided_at' => Carbon::now(),
        ])->save();
    }

    private function fail(PackageJob $job, string $reason): void
    {
        $this->settle($job, PackageJob::STATE_FAILED, $reason);
    }

    /** Package via `PluginPackager::export()`, the same path as `plugin:pack`/`widget:pack`. */
    private function export(array $item): string
    {
        // Via config so tests never write to, or sweep, the real offers directory.
        $dir = (string) config('dchat.offers_dir', storage_path('app/dchat/offers'));

        if (! is_dir($dir) && ! @mkdir($dir, 0775, true) && ! is_dir($dir)) {
            throw new DChatException('dchat::errors.export_dir_failed', ['dir' => $dir]);
        }

        $zipPath = $dir.'/'.$item['type'].'-'.$item['slug'].'-'.Str::random(8).'.zip';

        $this->packager->export($item['dir'], $zipPath);

        return $zipPath;
    }
}
