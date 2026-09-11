<?php

namespace App\Console\Commands;

use App\Support\DaemonManager;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * Rekonsiliasi daemon widget (metricsd/aichatd/…) dengan launchd. Idempoten:
 * build artefak yang belum ada → generate plist → bootstrap; daemon yang widget-nya
 * sudah dicopot → bootout + hapus plist. Dipicu otomatis oleh widget:install/uninstall
 * & RebuildAssetsJob — jarang dipanggil manual, tapi aman diulang.
 */
class DaemonSyncCommand extends Command
{
    protected $signature = 'daemon:sync
        {--slug= : Batasi ke satu widget (dipakai lifecycle install/uninstall)}
        {--purge : Saat melepas daemon orphan, hapus juga artefak storage/daemons/{slug}}
        {--force : Rebuild artefak walau sudah ada — WAJIB setelah ubah source daemon terkompilasi (mis. metricsd Go), karena build di-skip kalau binary sudah eksis}
        {--dry-run : Build + render plist tapi JANGAN sentuh launchctl (uji aman di produksi)}
        {--abaikan-runner : Jangan tanya drunnerd dulu — hanya kalau kamu yakin tak ada daemon yang sudah pindah tuan ke runner}';

    protected $description = 'Sinkronkan daemon widget (build + launchd) dengan himpunan widget terpasang';

    public function handle(DaemonManager $manager): int
    {
        $slug = $this->option('slug') ?: null;

        try {
            $summary = $manager->sync(
                $slug,
                (bool) $this->option('purge'),
                (bool) $this->option('dry-run'),
                (bool) $this->option('force'),
                (bool) $this->option('abaikan-runner'),
            );
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        if (empty($summary)) {
            $this->info('Tidak ada daemon untuk disinkronkan.');

            return self::SUCCESS;
        }

        foreach ($summary as $name => $action) {
            $this->line("  <info>{$name}</info>: {$action}");
        }

        return self::SUCCESS;
    }
}
