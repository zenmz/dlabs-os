<?php

namespace App\Console\Commands;

use App\Support\Daemon\BuildTarget;
use App\Support\DaemonManager;
use Illuminate\Console\Command;
use RuntimeException;

/** Build half of daemon:sync, usable where launchctl is absent (Docker image). */
class DaemonBuildCommand extends Command
{
    protected $signature = 'daemon:build
        {--slug=* : Limit to given slugs (repeatable); empty = all declared by manifests}
        {--lewati-runtime=* : Skip daemons with the given "runtime" (e.g. python). Used by the bundle path: artifacts that will not ship need not be built}
        {--target= : Target os-arch (e.g. linux-arm64, windows-amd64). Default: this machine}
        {--force : Rebuild even if the artifact already exists}';

    protected $description = 'Build daemon artifacts from manifest declarations, without launchd';

    public function handle(DaemonManager $manager): int
    {
        try {
            $sasaran = $this->option('target') ? BuildTarget::fromSpec($this->option('target')) : BuildTarget::host();
        } catch (\InvalidArgumentException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $semua = $manager->discover();
        $diminta = $this->option('slug');

        if ($diminta && $tak_dikenal = array_diff($diminta, array_keys($semua))) {
            $this->error('Slug not declared by any manifest: '.implode(', ', $tak_dikenal));

            return self::FAILURE;
        }

        $terpilih = $diminta ? array_intersect_key($semua, array_flip($diminta)) : $semua;

        // Skipped by RUNTIME, not package name, so new daemon packages build without touching this file.
        if ($dilewati = $this->option('lewati-runtime')) {
            foreach ($terpilih as $slug => $config) {
                if (in_array($config['runtime'] ?? '', $dilewati, true)) {
                    unset($terpilih[$slug]);
                    $this->line("  <comment>{$slug}</comment>: skipped (runtime ".$config['runtime'].')');
                }
            }
        }

        if (empty($terpilih)) {
            $this->info('No daemons declared.');

            return self::SUCCESS;
        }

        if (! $sasaran->equals(BuildTarget::host())) {
            $this->line("  <comment>target</comment>: {$sasaran} (cross-arch from ".BuildTarget::host().')');
        }

        foreach ($terpilih as $slug => $config) {
            try {
                $dibangun = $manager->build($slug, $config, (bool) $this->option('force'), $sasaran);
            } catch (RuntimeException $e) {
                $this->error($e->getMessage());

                return self::FAILURE;
            }

            $this->line("  <info>{$slug}</info>: ".($dibangun ? 'built' : 'skipped'));
        }

        return self::SUCCESS;
    }
}
