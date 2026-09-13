<?php

namespace App\Console\Commands;

use App\Support\Updater\UpdatePolicy;
use App\Support\Updater\Updater;
use Illuminate\Console\Command;

/**
 * Tarik commit baru lalu bangun ulang. Dijalankan drunner sebagai unit `oneshot`
 * (`daemons/drunner/units.d/core-self-update.json`), dan boleh dipanggil tangan.
 */
class UpdateApplyCommand extends Command
{
    protected $signature = 'update:apply
        {--only= : Batasi ke satu repo (mis. core, plugin:DProject)}
        {--terjadwal : Dipanggil unit terjadwal — hormati saklar pembaruan otomatis}
        {--dry-run : Laporkan yang AKAN ditarik, jangan tarik}
        {--no-rebuild : Tarik saja; jangan jalankan langkah pembangunan ulang}';

    protected $description = 'Terapkan commit baru dari git ke core & paket, lalu bangun ulang';

    public function handle(Updater $updater, UpdatePolicy $policy): int
    {
        // Saklarnya hanya menahan jalur TERJADWAL. Pemanggilan tangan — perintah ini tanpa
        // flag, atau tombol di layar — memang jalan pintasnya, dan itu disengaja.
        if ($this->option('terjadwal') && ! $policy->autoEnabled()) {
            $this->info('Pembaruan otomatis dimatikan; tak ada yang ditarik.');

            return self::SUCCESS;
        }

        $hasil = $updater->apply(
            $this->option('only') ?: null,
            (bool) $this->option('dry-run'),
            ! $this->option('no-rebuild'),
        );

        foreach ($hasil['repos'] as $repo) {
            $this->line(match ($repo['state']) {
                Updater::STATE_UPDATED => "  <info>{$repo['name']}</info>: ditarik {$repo['behind']} commit",
                Updater::STATE_BEHIND => "  <comment>{$repo['name']}</comment>: tertinggal {$repo['behind']} commit (dry-run)",
                Updater::STATE_SKIPPED => "  <comment>{$repo['name']}</comment>: dilewati — {$repo['reason']}",
                default => "  <info>{$repo['name']}</info>: terbaru",
            });
        }

        if ($hasil['changed'] === []) {
            $this->info('Tak ada yang ditarik.');

            return self::SUCCESS;
        }

        if ($hasil['rebuild'] === null) {
            $this->warn('Kode sudah berubah tapi belum dibangun ulang — jalankan `php artisan update:rebuild`.');

            return self::SUCCESS;
        }

        if (! $hasil['rebuild']['ok']) {
            $this->error('Pembangunan ulang gagal:');
            $this->line($hasil['rebuild']['output']);

            return self::FAILURE;
        }

        $this->info('Ditarik dan dibangun ulang.');

        return self::SUCCESS;
    }
}
