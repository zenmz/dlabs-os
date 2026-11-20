<?php

namespace App\Console\Commands;

use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Console\Command;

class LicenseGateCheck extends Command
{
    protected $signature = 'license:gate-check {--simulate : Show details of the simulated closed surfaces}';

    protected $description = 'Check core license gate readiness, trial status, and the impact of restricted-shell lockdown';

    public function handle(
        GateReadiness $readiness,
        LicenseService $license,
        TrialService $trials
    ): int {
        $summary = $readiness->summary();
        $armed = (bool) config('licensing.core_gate', false);

        $this->newLine();
        $this->info('=== CORE LICENSE GATE READINESS DIAGNOSTICS ===');
        $this->newLine();

        $this->table(
            ['Parameter', 'Status / Value'],
            [
                ['Core Gate Status', $armed ? '<fg=green>ARMED (Fail-Closed)</>' : '<fg=yellow>DISARMED (Fail-Open / Observing)</>'],
                ['Consecutive Healthy Days', ($summary['healthy_streak_days'] ?? 0).' days'],
                ['Total Days Observed', ($summary['observed_days'] ?? 0).' days'],
                ['Core License Status', $summary['core_status'] ?? 'unknown'],
                ['Core Access Allowed', ($summary['core_allowed'] ?? false) ? '<fg=green>Yes</>' : '<fg=red>No</>'],
            ]
        );

        $this->newLine();
        $this->info('=== TRIAL STATUS ===');

        $trialRows = [];
        foreach (['dlabsos-core', 'dlabsos-dkit'] as $prod) {
            $eval = $trials->evaluate($prod);
            $daysLeft = $eval->daysLeft();
            $trialRows[] = [
                $prod,
                $eval->state->value,
                $daysLeft !== null ? "{$daysLeft} days" : '-',
                $eval->clockSuspicious ? '<fg=red>SUSPICIOUS (Clock Rolled Back)</>' : '<fg=green>Normal</>',
            ];
        }

        $this->table(['Product', 'Trial Status', 'Trial Remaining', 'Clock Integrity'], $trialRows);

        $simulation = $readiness->simulate();
        $recovery = (array) config('licensing.recovery_surfaces', []);

        $this->newLine();
        $this->info('=== RESTRICTED SHELL SIMULATION ===');
        $this->line('Protected Recovery Surfaces (Stay Open): <fg=cyan>'.count($recovery).' surfaces</>');
        $pluginCount = count($simulation['plugins']);
        $widgetCount = count($simulation['widgets']);
        $this->line("Work Surfaces That Will Close: <fg=yellow>{$simulation['count']} surfaces</> ({$pluginCount} plugins, {$widgetCount} widgets)");

        if ($this->option('simulate')) {
            $this->newLine();
            $this->line('<fg=cyan>Recovery Surfaces:</> '.implode(', ', $recovery));
            $this->line('<fg=yellow>Closed Surfaces:</> '.implode(', ', $simulation['slugs']));
        }

        $this->newLine();

        return self::SUCCESS;
    }
}
