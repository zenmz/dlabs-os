<?php

namespace App\Console\Commands\Concerns;

use App\Support\PluginLifecycle;

/** Same code path as the UI (RebuildAssetsJob), with progress printed to the console. */
trait RunsPluginLifecycle
{
    protected function runRebuild(): bool
    {
        $this->newLine();
        $this->line('Applying changes (dump-autoload → build → migrate → daemon → reload)...');

        $result = app(PluginLifecycle::class)->rebuild(function (string $state, string $label, int $index, int $total, ?string $log): void {
            match ($state) {
                'running' => $this->line("  [{$index}/{$total}] {$label}…"),
                'failed' => $this->error("  ✗ {$label} failed:\n".($log ?: '(no output)')),
                'done' => $this->info('  ✓ Rebuild done.'),
                default => null,
            };
        });

        return $result['ok'];
    }
}
