<?php

namespace App\Console\Commands;

use App\Support\Updater\Updater;
use Illuminate\Console\Command;

/** Clean repos are listed too, so an empty screen is never read as "nothing was checked". */
class UpdateCheckCommand extends Command
{
    protected $signature = 'update:check {--only= : Limit to one repo (e.g. core, plugin:DProject)}';

    protected $description = 'Check for new commits in core and package repos without applying anything';

    public function handle(Updater $updater): int
    {
        $report = $updater->check($this->option('only') ?: null);

        if ($report === []) {
            $this->warn('No git clones in this installation — git-based updates have nothing to work with here.');

            return self::SUCCESS;
        }

        foreach ($report as $repo) {
            $this->line(match ($repo['state']) {
                Updater::STATE_BEHIND => "  <comment>{$repo['name']}</comment>: {$repo['behind']} commits behind",
                Updater::STATE_SKIPPED => "  <comment>{$repo['name']}</comment>: skipped — {$repo['reason']}",
                default => "  <info>{$repo['name']}</info>: up to date",
            });

            foreach ($repo['incoming'] as $commit) {
                $this->line("      {$commit}");
            }
        }

        return self::SUCCESS;
    }
}
