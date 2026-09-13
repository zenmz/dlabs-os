<?php

namespace App\Console\Commands;

use App\Support\PluginLifecycle;
use Illuminate\Console\Command;

/**
 * Langkah pembangunan ulang sesudah kode berubah — langkah yang sama persis dengan yang
 * dijalankan pemasangan paket (`PluginLifecycle`), karena yang dibutuhkan memang sama:
 * autoload, migrasi, bundel Vite, daemon, listener, worker.
 *
 * Berdiri sebagai perintah sendiri supaya `update:apply` bisa memanggilnya sebagai PROSES
 * BARU. Pohon kode yang barusan bergerak tak boleh dilanjutkan oleh proses PHP yang sudah
 * memuat sebagiannya sebelum bergerak.
 */
class UpdateRebuildCommand extends Command
{
    protected $signature = 'update:rebuild';

    protected $description = 'Bangun ulang instalasi setelah kode berubah (autoload, build, migrasi, daemon, reload)';

    public function handle(PluginLifecycle $lifecycle): int
    {
        $hasil = $lifecycle->rebuild(function (string $state, string $label) {
            if ($state === 'running') {
                $this->line("  {$label}…");
            }
        });

        if (! $hasil['ok']) {
            $this->error("Gagal di langkah \"{$hasil['failedStep']}\":");
            $this->line($hasil['log'] ?? '');

            return self::FAILURE;
        }

        $this->info('Instalasi dibangun ulang.');

        return self::SUCCESS;
    }
}
