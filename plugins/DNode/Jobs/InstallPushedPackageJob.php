<?php

namespace App\Plugins\DNode\Jobs;

use App\Jobs\RebuildAssetsJob;
use App\Plugins\DNode\Models\PushJob;
use App\Plugins\DNode\Support\DNodeException;
use App\Plugins\DNode\Support\DNodeMailbox;
use App\Plugins\DNode\Support\NodeCapabilities;
use App\Plugins\DNode\Support\PackageCatalog;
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
 * Pasang paket yang dikirim node pengelola.
 *
 * WAJIB antrean, bukan inline di listener: pemanggilnya berjalan di dalam koneksi SSE
 * `p2p:listen`, dan satu tarikan blob bisa memakan 30 detik per operasi baca untuk
 * berkas sampai 64 MB. Menahan listener berarti menunda SEMUA frame mailbox lain —
 * termasuk pesan chat dan order milik paket lain (pola sama `FetchPurchasedArtifactJob`).
 */
class InstallPushedPackageJob implements ShouldBeUnique, ShouldQueue
{
    use Dispatchable, InteractsWithQueue, Queueable, SerializesModels;

    /** Cukup untuk 64 MB lewat jalur lambat + `npm run build` di ujungnya. */
    public int $timeout = 1200;

    public int $tries = 3;

    /** Pengirim bisa saja mati persis sesudah mengabari — mundur agak jauh, bukan menyerah. */
    public array $backoff = [60, 300];

    /**
     * Harus melebihi umur terburuk job ini (3 × 1200 + 60 + 300), kalau tidak kuncinya
     * habis selagi job masih hidup dan `install-request` yang datang dua kali
     * (mailbox at-least-once) mengantrekan pemasangan kedua di tengah yang pertama.
     */
    public int $uniqueFor = 4000;

    public function __construct(public string $jobId) {}

    public function uniqueId(): string
    {
        return $this->jobId;
    }

    public function handle(P2pService $p2p, PluginPackager $packager): void
    {
        $job = PushJob::firstWhere('job_id', $this->jobId);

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

            // Rebuild SESUDAH job ditandai selesai dan hasilnya dilaporkan: rebuild
            // memanggil `octane:reload`, dan proses yang melaporkan hasilnya bisa ikut
            // terpotong di situ.
            RebuildAssetsJob::enqueue("install {$job->type}:{$job->slug} (dari node lain)");
        } catch (Throwable $e) {
            $job->forceFill(['state' => 'failed', 'reason' => $e->getMessage()])->save();
            $this->report($p2p, $job);

            throw $e;
        }
    }

    /** Pastikan byte artefak ada lokal, lalu buktikan hash-nya sebelum apa pun dibuka. */
    private function materialize(P2pService $p2p, PushJob $job): string
    {
        if (! $p2p->blobHas($job->artifact_sha256)) {
            $pulled = $p2p->blobPull($job->peer_endpoint_id, $job->artifact_sha256, 300);

            if (! $pulled) {
                throw new DNodeException('dnode::errors.sender_lacks_bytes');
            }
        }

        $path = $p2p->blobPath($job->artifact_sha256);

        // Kernel sudah memverifikasi sha256 saat menyimpan, dan kita memeriksanya lagi
        // di sini: jeda antara "tersimpan" dan "dibuka" adalah jendela di mana berkas
        // bisa berubah, dan biayanya cuma satu hash.
        $actual = hash_file('sha256', $path);

        if (! is_string($actual) || ! hash_equals($job->artifact_sha256, $actual)) {
            throw new DNodeException('dnode::errors.sha256_mismatch');
        }

        return $path;
    }

    /** @return array{slug: string, name: string, version: ?string} */
    private function import(PluginPackager $packager, PushJob $job, string $zipPath): array
    {
        $manifest = $this->readManifest($zipPath);

        if (($manifest['slug'] ?? null) !== $job->slug) {
            throw new DNodeException('dnode::errors.slug_mismatch');
        }

        // Paket protected adalah bagian OS-nya sendiri; menerima kiriman yang
        // menimpanya berarti memberi node lain jalan mengganti DSystem/DChat/DNode
        // di mesin ini. Yang ditukar bukan cuma fitur — DNode sendiri adalah
        // gerbangnya.
        //
        // Yang dibaca manifest TERPASANG, bukan manifest di dalam zip: flag di zip
        // dikuasai pengirim, jadi kiriman ber-slug `dchat` tanpa `"protected": true`
        // akan lolos cek yang membaca dirinya sendiri.
        $terpasang = (new PackageCatalog)->find($job->type, $job->slug);

        if ($terpasang !== null && $terpasang['protected']) {
            throw new DNodeException('dnode::errors.protected_package');
        }

        // Paket yang BELUM terpasang tetap tak boleh menyatakan diri protected: ia akan
        // jadi paket yang tak bisa dicopot lagi lewat jalur normal.
        if ($terpasang === null && ProtectedPackage::fromManifest($manifest)) {
            throw new DNodeException('dnode::errors.protected_package');
        }

        $hasDaemon = isset($manifest['daemon']) || isset($manifest['daemons']);
        $kapabilitas = NodeCapabilities::current();

        if ($hasDaemon && ($kapabilitas['daemon_runner'] ?? false) !== true) {
            throw new DNodeException('dnode::errors.daemon_no_runner_here');
        }

        // Dulu diperiksa di sisi pengirim lewat cache kapabilitas node yang dikelola.
        // Cache itu ikut hilang bersama adopsi, dan mesin ini memang satu-satunya yang
        // tahu pasti: paket ber-frontend yang dipasang tanpa `npm` tak akan pernah punya
        // bundle, jadi window-nya terbuka kosong tanpa satu pun galat.
        if (($kapabilitas['frontend_build'] ?? false) !== true && $this->zipHasFrontend($zipPath)) {
            throw new DNodeException('dnode::errors.frontend_no_npm_here');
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
            throw new DNodeException('dnode::errors.zip_unreadable');
        }

        try {
            $raw = $zip->getFromName('manifest.json');
        } finally {
            $zip->close();
        }

        $manifest = is_string($raw) ? json_decode($raw, true) : null;

        if (! is_array($manifest)) {
            throw new DNodeException('dnode::errors.manifest_missing');
        }

        return $manifest;
    }

    private function report(P2pService $p2p, PushJob $job): void
    {
        try {
            $p2p->mailboxSend(
                $job->peer_endpoint_id,
                DNodeMailbox::APP,
                DNodeMailbox::TYPE_INSTALL_RESULT,
                DNodeMailbox::installResultId($job->job_id, $job->state),
                [
                    'job_id' => $job->job_id,
                    'state' => $job->state,
                    'reason' => $job->reason,
                    'slug' => $job->slug,
                    'version' => $job->version,
                ],
            );
        } catch (Throwable) {
            // Laporan gagal terkirim tak boleh membatalkan pemasangan yang sudah terjadi;
            // keadaan sebenarnya tetap ada di `dnode_jobs` mesin ini.
        }
    }
}
