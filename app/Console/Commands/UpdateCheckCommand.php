<?php

namespace App\Console\Commands;

use App\Support\Updater\Updater;
use Illuminate\Console\Command;

/**
 * Lapor keadaan tiap clone tanpa menyentuh apa pun. Repo yang bersih dan mutakhir juga
 * ikut disebut: daftar yang hanya memuat yang bermasalah mengajari orang membaca sekilas
 * dan menyimpulkan "tak ada yang diperiksa" dari layar yang kosong.
 */
class UpdateCheckCommand extends Command
{
    protected $signature = 'update:check {--only= : Batasi ke satu repo (mis. core, plugin:DProject)}';

    protected $description = 'Periksa commit baru di repo core & paket, tanpa menerapkan apa pun';

    public function handle(Updater $updater): int
    {
        $report = $updater->check($this->option('only') ?: null);

        if ($report === []) {
            $this->warn('Tak ada clone git di instalasi ini — pembaruan lewat git tak punya pegangan di sini.');

            return self::SUCCESS;
        }

        foreach ($report as $repo) {
            $this->line(match ($repo['state']) {
                Updater::STATE_BEHIND => "  <comment>{$repo['name']}</comment>: tertinggal {$repo['behind']} commit",
                Updater::STATE_SKIPPED => "  <comment>{$repo['name']}</comment>: dilewati — {$repo['reason']}",
                default => "  <info>{$repo['name']}</info>: terbaru",
            });

            foreach ($repo['incoming'] as $commit) {
                $this->line("      {$commit}");
            }
        }

        return self::SUCCESS;
    }
}
