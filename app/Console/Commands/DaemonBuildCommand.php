<?php

namespace App\Console\Commands;

use App\Support\Daemon\BuildTarget;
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
        {--lewati-runtime=* : Lewati daemon ber-"runtime" tertentu (mis. python). Dipakai jalur bundle: artefak yang tak akan ikut terbawa tak perlu dibangun}
        {--target= : Sasaran os-arch (mis. linux-arm64, windows-amd64). Bawaan: mesin ini}
        {--force : Bangun ulang walau artefaknya sudah ada}';

    protected $description = 'Bangun artefak daemon dari deklarasi manifest, tanpa launchd';

    public function handle(DaemonManager $manager): int
    {
        try {
            $sasaran = $this->option('target') ? BuildTarget::dari($this->option('target')) : BuildTarget::host();
        } catch (\InvalidArgumentException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $semua = $manager->discover();
        $diminta = $this->option('slug');

        if ($diminta && $tak_dikenal = array_diff($diminta, array_keys($semua))) {
            $this->error('Slug tak dideklarasikan manifest mana pun: '.implode(', ', $tak_dikenal));

            return self::FAILURE;
        }

        $terpilih = $diminta ? array_intersect_key($semua, array_flip($diminta)) : $semua;

        // Dilewati berdasarkan RUNTIME, bukan nama paket: kode di sini tak boleh memuat
        // daftar daemon — itu yang membuat paket ber-daemon baru ikut terbangun tanpa
        // berkas ini disentuh.
        if ($dilewati = $this->option('lewati-runtime')) {
            foreach ($terpilih as $slug => $config) {
                if (in_array($config['runtime'] ?? '', $dilewati, true)) {
                    unset($terpilih[$slug]);
                    $this->line("  <comment>{$slug}</comment>: dilewati (runtime ".$config['runtime'].')');
                }
            }
        }

        if (empty($terpilih)) {
            $this->info('Tidak ada daemon yang dideklarasikan.');

            return self::SUCCESS;
        }

        if (! $sasaran->sama(BuildTarget::host())) {
            $this->line("  <comment>sasaran</comment>: {$sasaran} (lintas-arch dari ".BuildTarget::host().')');
        }

        foreach ($terpilih as $slug => $config) {
            try {
                $dibangun = $manager->build($slug, $config, (bool) $this->option('force'), $sasaran);
            } catch (RuntimeException $e) {
                $this->error($e->getMessage());

                return self::FAILURE;
            }

            $this->line("  <info>{$slug}</info>: ".($dibangun ? 'dibangun' : 'dilewati'));
        }

        return self::SUCCESS;
    }
}
