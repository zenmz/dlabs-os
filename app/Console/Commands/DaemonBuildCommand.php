<?php

namespace App\Console\Commands;

use App\Support\DaemonManager;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * Bangun artefak daemon tanpa menyentuh launchd — bagian build dari `daemon:sync`,
 * dipisah supaya bisa dipanggil di lingkungan yang tak punya launchctl (image Docker).
 */
class DaemonBuildCommand extends Command
{
    protected $signature = 'daemon:build
        {--slug=* : Batasi ke slug tertentu (boleh diulang); kosong = semua yang dideklarasikan manifest}
        {--force : Bangun ulang walau artefaknya sudah ada}';

    protected $description = 'Bangun artefak daemon dari deklarasi manifest, tanpa launchd';

    public function handle(DaemonManager $manager): int
    {
        $semua = $manager->discover();
        $diminta = $this->option('slug');

        if ($diminta && $tak_dikenal = array_diff($diminta, array_keys($semua))) {
            $this->error('Slug tak dideklarasikan manifest mana pun: '.implode(', ', $tak_dikenal));

            return self::FAILURE;
        }

        $terpilih = $diminta ? array_intersect_key($semua, array_flip($diminta)) : $semua;

        if (empty($terpilih)) {
            $this->info('Tidak ada daemon yang dideklarasikan.');

            return self::SUCCESS;
        }

        foreach ($terpilih as $slug => $config) {
            try {
                $dibangun = $manager->build($slug, $config, (bool) $this->option('force'));
            } catch (RuntimeException $e) {
                $this->error($e->getMessage());

                return self::FAILURE;
            }

            $this->line("  <info>{$slug}</info>: ".($dibangun ? 'dibangun' : 'dilewati'));
        }

        return self::SUCCESS;
    }
}
