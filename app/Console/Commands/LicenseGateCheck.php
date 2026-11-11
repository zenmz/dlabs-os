<?php

namespace App\Console\Commands;

use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Console\Command;

class LicenseGateCheck extends Command
{
    protected $signature = 'license:gate-check {--simulate : Tampilkan rincian simulasi permukaan yang tertutup}';

    protected $description = 'Periksa status kesiapan gerbang lisensi core, masa coba, dan dampak penguncian restricted shell';

    public function handle(
        GateReadiness $readiness,
        LicenseService $license,
        TrialService $trials
    ): int {
        $summary = $readiness->summary();
        $armed = (bool) config('licensing.core_gate', false);

        $this->newLine();
        $this->info('=== DIAGNOSTIK KESIAPAN GERBANG LISENSI CORE ===');
        $this->newLine();

        $this->table(
            ['Parameter', 'Status / Nilai'],
            [
                ['Status Gerbang Core Gate', $armed ? '<fg=green>ARMED (Fail-Closed)</>' : '<fg=yellow>DISARMED (Fail-Open / Observasi)</>'],
                ['Hari Sehat Berturut-turut', ($summary['healthy_streak_days'] ?? 0).' hari'],
                ['Total Hari Teramati', ($summary['observed_days'] ?? 0).' hari'],
                ['Status Core License', $summary['core_status'] ?? 'unknown'],
                ['Akses Core Diizinkan', ($summary['core_allowed'] ?? false) ? '<fg=green>Ya</>' : '<fg=red>Tidak</>'],
            ]
        );

        // Ringkasan Masa Coba Produk Utama
        $this->newLine();
        $this->info('=== STATUS MASA COBA (TRIAL) ===');

        $trialRows = [];
        foreach (['dlabsos-core', 'dlabsos-dkit'] as $prod) {
            $eval = $trials->evaluate($prod);
            $daysLeft = $eval->daysLeft();
            $trialRows[] = [
                $prod,
                $eval->state->value,
                $daysLeft !== null ? "{$daysLeft} hari" : '-',
                $eval->clockSuspicious ? '<fg=red>MENCURIGAKAN (Jam Mundur)</>' : '<fg=green>Normal</>',
            ];
        }

        $this->table(['Produk', 'Status Trial', 'Sisa Masa Coba', 'Integritas Jam'], $trialRows);

        // Simulasi Permukaan
        $simulation = $readiness->simulate();
        $recovery = (array) config('licensing.recovery_surfaces', []);

        $this->newLine();
        $this->info('=== SIMULASI RESTRICTED SHELL ===');
        $this->line("Permukaan Pemulihan Terlindungi (Tetap Terbuka): <fg=cyan>".count($recovery)." permukaan</>");
        $pluginCount = count($simulation['plugins']);
        $widgetCount = count($simulation['widgets']);
        $this->line("Permukaan Kerja yang Akan Tertutup: <fg=yellow>{$simulation['count']} permukaan</> ({$pluginCount} plugin, {$widgetCount} widget)");

        if ($this->option('simulate')) {
            $this->newLine();
            $this->line('<fg=cyan>Permukaan Pemulihan:</> '.implode(', ', $recovery));
            $this->line('<fg=yellow>Permukaan Tertutup:</> '.implode(', ', $simulation['slugs']));
        }

        $this->newLine();

        return self::SUCCESS;
    }
}
