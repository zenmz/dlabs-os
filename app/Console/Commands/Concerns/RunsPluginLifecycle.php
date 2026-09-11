<?php

namespace App\Console\Commands\Concerns;

use App\Support\PluginLifecycle;

/**
 * Jalankan orkestrasi rebuild (App\Support\PluginLifecycle) dari command CLI dengan output
 * progress ke console — code path yang SAMA dengan jalur UI (RebuildAssetsJob). Dipakai
 * plugin/widget:install & :uninstall supaya install CLI tak lagi cuma mencetak instruksi manual.
 */
trait RunsPluginLifecycle
{
    protected function runRebuild(): bool
    {
        $this->newLine();
        $this->line('Menerapkan perubahan (dump-autoload → build → migrate → daemon → reload)...');

        $result = app(PluginLifecycle::class)->rebuild(function (string $state, string $label, int $index, int $total, ?string $log): void {
            match ($state) {
                'running' => $this->line("  [{$index}/{$total}] {$label}…"),
                'failed' => $this->error("  ✗ {$label} gagal:\n".($log ?: '(tak ada output)')),
                'done' => $this->info('  ✓ Rebuild selesai.'),
                default => null,
            };
        });

        return $result['ok'];
    }
}
