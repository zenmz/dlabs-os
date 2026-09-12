<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Package\ArtifactFetcher;
use App\Plugins\DMarket\Package\PackageStore;
use Illuminate\Console\Command;

/**
 * Tarik byte artifact sebuah release lalu verifikasi
 * (40-package-delivery.md). Berhenti di "terverifikasi + tersimpan" — pemasangan
 * adalah langkah terpisah (`package:install`), supaya operator bisa memastikan
 * byte-nya sah tanpa mengubah apa pun di instalasi.
 */
class PackageFetchCommand extends Command
{
    protected $signature = 'package:fetch
        {release-id : release_id yang byte-nya mau diambil}
        {--from=* : endpoint_id peer yang diyakini punya byte (mis. penjual); boleh berulang}
        {--file= : ambil dari file lokal (unduhan HTTPS/flashdisk) alih-alih jaringan}';

    protected $description = 'Tarik + verifikasi byte artifact sebuah PackageRelease';

    public function handle(PackageStore $packages, ArtifactFetcher $fetcher): int
    {
        $releaseId = (string) $this->argument('release-id');
        $release = $packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            $this->error("Release {$releaseId} tak dikenal atau metadatanya belum terverifikasi di node ini.");
            $this->line('Jalankan `php artisan catalog:catch-up` dulu supaya metadata release + cert penerbitnya tiba.');

            return self::FAILURE;
        }

        if ($packages->isWithdrawn($releaseId)) {
            $this->error("Release {$releaseId} sudah DITARIK penerbit — install baru diblokir.");

            return self::FAILURE;
        }

        $this->line("Produk   : {$release->productId} {$release->version}");
        $this->line("Artifact : {$release->artifactHash} ({$release->artifactSize} byte)");

        $result = $fetcher->fetch($release, (array) $this->option('from'), $this->option('file'));

        foreach ($result->attempts as $attempt) {
            $this->line("  · {$attempt}");
        }

        if (! $result->ok) {
            $this->error($result->reason);

            return self::FAILURE;
        }

        $this->info("Terverifikasi dari {$result->source}");
        $this->line($result->path);
        $this->line("Pasang dengan: php artisan package:install {$releaseId}");

        return self::SUCCESS;
    }
}
