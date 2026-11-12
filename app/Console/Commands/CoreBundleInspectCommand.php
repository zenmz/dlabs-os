<?php

namespace App\Console\Commands;

use App\Support\Release\BundleInspector;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/**
 * Memeriksa kelayakan struktural, kelengkapan berkas wajib, magic bytes binary engine,
 * serta validitas skrip installer (install.ps1 / install.sh) sebelum rilis disahkan.
 *
 * WHY: Pengujian fisik di mesin Windows sesungguhnya membutuhkan lingkungan terpisah,
 * namun verifikasi struktural dan statis (magic bytes PE, parser PowerShell, validasi shims)
 * dapat dan harus dilakukan secara deterministik pada semua pipeline pengujian core.
 */
class CoreBundleInspectCommand extends Command
{
    protected $signature = 'core:bundle-inspect
        {artefak : Path artefak (.tar.gz atau .zip) yang akan diinspeksi}
        {--json : Format keluaran dalam bentuk JSON}';

    protected $description = 'Inspeksi kelayakan struktural, binary magic bytes, dan sintaks skrip artefak rilis core';

    public function handle(BundleInspector $inspector): int
    {
        $path = (string) $this->argument('artefak');

        try {
            $report = $inspector->inspect($path);
        } catch (Throwable $e) {
            $this->error("Gagal melakukan inspeksi artefak: {$e->getMessage()}");

            return self::FAILURE;
        }

        if ($this->option('json')) {
            $this->line(json_encode($report->toArray(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));

            return $report->isPassed() ? self::SUCCESS : self::FAILURE;
        }

        $this->info("====================================================");
        $this->info("  DLabs Core Bundle Inspector & Structural Verifier  ");
        $this->info("====================================================");
        $this->line("Artefak  : <comment>{$report->artifactPath}</comment>");
        $this->line("Target   : <comment>{$report->targetOs} ({$report->targetArch})</comment>");
        $this->line("Ukuran   : <comment>".number_format($report->sizeBytes / (1024 * 1024), 2)." MB</comment>");
        $this->line("Entri    : <comment>".($report->getDetail('total_entries') ?? 0)." berkas/direktori</comment>");
        $this->newLine();

        $this->line('<info>Pemeriksaan Berhasil ('.count($report->passedChecks).'):</info>');
        foreach ($report->passedChecks as $pass) {
            $this->line("  <fg=green>[✓]</> {$pass}");
        }

        if (! empty($report->warnings)) {
            $this->newLine();
            $this->line('<comment>Peringatan ('.count($report->warnings).'):</comment>');
            foreach ($report->warnings as $warn) {
                $this->line("  <fg=yellow>[!]</> {$warn['message']}");
            }
        }

        if (! empty($report->failures)) {
            $this->newLine();
            $this->line('<fg=red;options=bold>Pelanggaran / Kegagalan ('.count($report->failures).'):</>');
            foreach ($report->failures as $fail) {
                $this->line("  <fg=red>[✗]</> [{$fail['check']}] {$fail['message']}");
            }
        }

        $this->newLine();
        $this->info("====================================================");
        if ($report->isPassed()) {
            $this->info("STATUS: LULUS (Artefak siap untuk ditandatangani dan didistribusikan)");

            return self::SUCCESS;
        }

        $this->error("STATUS: GAGAL (Ditemukan ".count($report->failures)." masalah kritis)");

        return self::FAILURE;
    }
}
