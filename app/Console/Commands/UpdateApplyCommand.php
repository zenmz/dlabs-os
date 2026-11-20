<?php

namespace App\Console\Commands;

use App\Support\Updater\UpdatePolicy;
use App\Support\Updater\Updater;
use Illuminate\Console\Command;

/** Pull new commits and rebuild; run by drunner as a `oneshot` unit and callable by hand. */
class UpdateApplyCommand extends Command
{
    protected $signature = 'update:apply
        {--only= : Limit to one repo (e.g. core, plugin:DProject)}
        {--terjadwal : Called by the scheduled unit — honors the auto-update switch}
        {--dry-run : Report what WOULD be pulled, do not pull}
        {--no-rebuild : Pull only; skip the rebuild step}';

    protected $description = 'Apply new git commits to core and packages, then rebuild';

    public function handle(Updater $updater, UpdatePolicy $policy): int
    {
        // The switch only gates the SCHEDULED path; manual calls bypass it on purpose.
        if ($this->option('terjadwal') && ! $policy->autoEnabled()) {
            $this->info('Automatic updates are disabled; nothing pulled.');

            return self::SUCCESS;
        }

        $hasil = $updater->apply(
            $this->option('only') ?: null,
            (bool) $this->option('dry-run'),
            ! $this->option('no-rebuild'),
        );

        foreach ($hasil['repos'] as $repo) {
            $this->line(match ($repo['state']) {
                Updater::STATE_UPDATED => "  <info>{$repo['name']}</info>: pulled {$repo['behind']} commits",
                Updater::STATE_BEHIND => "  <comment>{$repo['name']}</comment>: {$repo['behind']} commits behind (dry-run)",
                Updater::STATE_SKIPPED => "  <comment>{$repo['name']}</comment>: skipped — {$repo['reason']}",
                default => "  <info>{$repo['name']}</info>: up to date",
            });
        }

        if ($hasil['changed'] === []) {
            $this->info('Nothing pulled.');

            return self::SUCCESS;
        }

        if ($hasil['rebuild'] === null) {
            $this->warn('Code changed but not rebuilt — run `php artisan update:rebuild`.');

            return self::SUCCESS;
        }

        if (! $hasil['rebuild']['ok']) {
            $this->error('Rebuild failed:');
            $this->line($hasil['rebuild']['output']);

            return self::FAILURE;
        }

        $this->info('Pulled and rebuilt.');

        return self::SUCCESS;
    }
}
