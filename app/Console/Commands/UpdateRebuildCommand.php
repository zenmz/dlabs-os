<?php

namespace App\Console\Commands;

use App\Support\PluginLifecycle;
use Illuminate\Console\Command;

/** Standalone so `update:apply` can run it as a NEW process; a PHP process that loaded the old tree must not continue. */
class UpdateRebuildCommand extends Command
{
    protected $signature = 'update:rebuild';

    protected $description = 'Rebuild the installation after code changes (autoload, build, migrations, daemons, reload)';

    public function handle(PluginLifecycle $lifecycle): int
    {
        $hasil = $lifecycle->rebuild(function (string $state, string $label) {
            if ($state === 'running') {
                $this->line("  {$label}…");
            }
        });

        if (! $hasil['ok']) {
            $this->error("Failed at step \"{$hasil['failedStep']}\":");
            $this->line($hasil['log'] ?? '');

            return self::FAILURE;
        }

        $this->info('Installation rebuilt.');

        return self::SUCCESS;
    }
}
