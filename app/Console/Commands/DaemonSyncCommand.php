<?php

namespace App\Console\Commands;

use App\Support\DaemonManager;
use Illuminate\Console\Command;
use RuntimeException;

/** Idempotent: builds missing artifacts, writes plists and bootstraps; boots out daemons whose widget is gone. */
class DaemonSyncCommand extends Command
{
    protected $signature = 'daemon:sync
        {--slug= : Limit to one widget (used by the install/uninstall lifecycle)}
        {--purge : When releasing orphan daemons, also delete the storage/daemons/{slug} artifact}
        {--force : Rebuild artifacts even if present — REQUIRED after changing compiled daemon sources (e.g. metricsd Go), since the build is skipped when the binary exists}
        {--dry-run : Build and render plists but do NOT touch launchctl (safe to try in production)}
        {--abaikan-runner : Do not ask drunnerd first — only if you are sure no daemon has moved to the runner}';

    protected $description = 'Sync widget daemons (build + launchd) with the installed widget set';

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
            $this->info('No daemons to sync.');

            return self::SUCCESS;
        }

        foreach ($summary as $name => $action) {
            $this->line("  <info>{$name}</info>: {$action}");
        }

        return self::SUCCESS;
    }
}
