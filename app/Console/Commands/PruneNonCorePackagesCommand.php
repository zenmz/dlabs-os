<?php

namespace App\Console\Commands;

use App\Support\ProtectedPackage;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\File;

/**
 * Buang paket yang tak dikirim bersama core (ADR-016), supaya image core hanya
 * memuat yang bertanda `"protected": true`. Dijalankan di hulu pipeline Docker —
 * sebelum `npm run build` dan `daemon:build`, karena keduanya memindai direktori
 * paket, bukan daftar di Dockerfile.
 */
class PruneNonCorePackagesCommand extends Command
{
    protected $signature = 'package:prune-noncore
        {--dry-run : Laporkan saja, jangan hapus apa pun}';

    protected $description = 'Buang plugin & widget non-core dari pohon sumber (penanda: "protected": true)';

    public function handle(): int
    {
        $dry = (bool) $this->option('dry-run');
        $dibuang = 0;

        foreach (['plugins', 'widgets'] as $jenis) {
            $akar = base_path($jenis);

            if (! is_dir($akar)) {
                continue;
            }

            foreach (File::directories($akar) as $dir) {
                if (ProtectedPackage::fromManifestPath($dir.'/manifest.json')) {
                    continue;
                }

                $nama = basename($dir);
                $this->line("  <comment>{$jenis}/{$nama}</comment>: ".($dry ? 'akan dibuang' : 'dibuang'));
                $dibuang++;

                if (! $dry) {
                    File::deleteDirectory($dir);
                }
            }
        }

        $this->info($dibuang === 0
            ? 'Tidak ada paket non-core — pohon sumber sudah core.'
            : "{$dibuang} paket non-core ".($dry ? 'terdeteksi.' : 'dibuang.'));

        return self::SUCCESS;
    }
}
