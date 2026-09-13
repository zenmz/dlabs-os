<?php

namespace App\Plugins\DChat\Support;

use App\Plugins\DChat\Models\PackageJob;
use App\Services\P2pService;
use App\Support\PluginPackager;
use Illuminate\Support\Carbon;
use Illuminate\Support\Str;
use Throwable;

/**
 * Tawarkan paket terpasang ke node lain, lalu — kalau tawarannya diterima — dorong
 * byte-nya lewat blob store kernel.
 *
 * Dua fase, dan urutannya yang penting. `POST /blobs` di daemon menulis salinan lokal
 * LALU streaming ke peer, jadi mendorong byte bersamaan dengan tawaran berarti 64 MB
 * mendarat sebelum ada keputusan apa pun — dan blob yang dipin kebal TTL maupun LRU.
 * Karena itu zip menunggu di disk sendiri (`storage/app/dchat/offers/`) sampai penerima
 * menekan Pasang.
 *
 * Byte tak pernah lewat mailbox: amplopnya berplafon 2 MiB, blob kernel 64 MB.
 */
final class PackagePush
{
    /** Plafon kernel (`MAX_BLOB`, daemons/p2p/src/blob.rs), tanpa resume. */
    public const MAX_ARTIFACT_BYTES = 64 * 1024 * 1024;

    public function __construct(
        private readonly P2pService $p2p,
        private readonly PluginPackager $packager,
        private readonly PackageCatalog $catalog,
    ) {}

    /** Fase 1: bungkus, simpan di disk sendiri, tawarkan metadata-nya. */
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

    /**
     * Fase 2: penerima sudah menekan Pasang — dorong byte, lalu kabari bahwa ia boleh
     * ditarik. Pin dipasang di sini, bukan saat menawarkan: sebelum ada keputusan tak
     * ada byte yang perlu dilindungi dari penyapu.
     */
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

    /** Tawaran yang tak jadi: artefaknya dibuang, tak menunggu penyapu mana pun. */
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

    /**
     * Bungkus lewat `PluginPackager::export()` — jalur yang sama dengan
     * `plugin:pack`/`widget:pack`, supaya isi `.zip` kiriman identik dengan yang
     * dipasang tangan.
     */
    private function export(array $item): string
    {
        // Lewat config supaya test tak pernah menulis — apalagi menyapu — direktori
        // tawaran yang sungguhan; `glob()+unlink` di tearDown pernah menghapus artefak
        // tawaran hidup milik pemakai.
        $dir = (string) config('dchat.offers_dir', storage_path('app/dchat/offers'));

        if (! is_dir($dir) && ! @mkdir($dir, 0775, true) && ! is_dir($dir)) {
            throw new DChatException('dchat::errors.export_dir_failed', ['dir' => $dir]);
        }

        $zipPath = $dir.'/'.$item['type'].'-'.$item['slug'].'-'.Str::random(8).'.zip';

        $this->packager->export($item['dir'], $zipPath);

        return $zipPath;
    }
}
