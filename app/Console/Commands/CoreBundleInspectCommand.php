<?php

namespace App\Console\Commands;

use App\Support\Release\BundleInspector;
use Illuminate\Console\Command;
use Throwable;

class CoreBundleInspectCommand extends Command
{
    protected $signature = 'core:bundle-inspect
        {artefak : Artifact path (.tar.gz or .zip) to inspect}
        {--json : Output as JSON}';

    protected $description = 'Inspect structure, binary magic bytes, and script syntax of a core release artifact';

    public function handle(BundleInspector $inspector): int
    {
        $path = (string) $this->argument('artefak');

        try {
            $report = $inspector->inspect($path);
        } catch (Throwable $e) {
            $this->error("Artifact inspection failed: {$e->getMessage()}");

            return self::FAILURE;
        }

        if ($this->option('json')) {
            $this->line(json_encode($report->toArray(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));

            return $report->isPassed() ? self::SUCCESS : self::FAILURE;
        }

        $this->info('====================================================');
        $this->info('  DLabs Core Bundle Inspector & Structural Verifier  ');
        $this->info('====================================================');
        $this->line("Artifact : <comment>{$report->artifactPath}</comment>");
        $this->line("Target   : <comment>{$report->targetOs} ({$report->targetArch})</comment>");
        $this->line('Size     : <comment>'.number_format($report->sizeBytes / (1024 * 1024), 2).' MB</comment>');
        $this->line('Entri    : <comment>'.($report->getDetail('total_entries') ?? 0).' files/directories</comment>');
        $this->newLine();

        $this->line('<info>Checks passed ('.count($report->passedChecks).'):</info>');
        foreach ($report->passedChecks as $pass) {
            $this->line("  <fg=green>[✓]</> {$pass}");
        }

        if (! empty($report->warnings)) {
            $this->newLine();
            $this->line('<comment>Warnings ('.count($report->warnings).'):</comment>');
            foreach ($report->warnings as $warn) {
                $this->line("  <fg=yellow>[!]</> {$warn['message']}");
            }
        }

        if (! empty($report->failures)) {
            $this->newLine();
            $this->line('<fg=red;options=bold>Violations / Failures ('.count($report->failures).'):</>');
            foreach ($report->failures as $fail) {
                $this->line("  <fg=red>[✗]</> [{$fail['check']}] {$fail['message']}");
            }
        }

        $this->newLine();
        $this->info('====================================================');
        if ($report->isPassed()) {
            $this->info('STATUS: PASSED (artifact is ready to be signed and distributed)');

            return self::SUCCESS;
        }

        $this->error('STATUS: FAILED ('.count($report->failures).' critical issues found)');

        return self::FAILURE;
    }
}
