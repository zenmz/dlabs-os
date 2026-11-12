<?php

namespace App\Console\Commands;

use App\Services\System\DaemonHealthService;
use Illuminate\Console\Command;

/**
 * Tampilkan status operasional seluruh daemon latar belakang di bawah pengawasan drunnerd.
 *
 * WHY: Memberikan visibilitas cepat di terminal pengembang mengenai kesehatan proses
 * tanpa perlu mengingat sintaks drunnerctl atau memeriksa berkas state secara manual.
 */
class RunnerStatusCommand extends Command
{
    protected $signature = 'runner:status
        {--json : Format keluaran dalam bentuk JSON}';

    protected $description = 'Tampilkan status operasional seluruh daemon latar belakang (drunnerd)';

    public function handle(DaemonHealthService $healthService): int
    {
        $status = $healthService->getDaemonsStatus();

        if ($this->option('json')) {
            $this->line(json_encode($status, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));

            return self::SUCCESS;
        }

        $this->info('====================================================');
        $this->info('      DLabsOS Daemon & System Health Status         ');
        $this->info('====================================================');
        $this->line('Runner Host  : <comment>'.$status['runner_url'].'</comment>');
        $this->line('Runner State : '.($status['runner_online'] ? '<fg=green>[ONLINE]</>' : '<fg=red>[OFFLINE]</>'));

        if (! empty($status['message'])) {
            $this->line('Catatan      : <fg=yellow>'.$status['message'].'</>');
        }

        $this->newLine();

        if (empty($status['daemons'])) {
            $this->warn('Tidak ada unit daemon yang dilaporkan aktif.');
        } else {
            $rows = [];
            foreach ($status['daemons'] as $d) {
                $statusColor = $d['is_running'] ? 'green' : ($d['is_failed'] ? 'red' : 'yellow');
                $rows[] = [
                    $d['slug'],
                    $d['kind'],
                    "<fg={$statusColor}>".strtoupper($d['status'])."</>",
                    $d['pid'] ?? '-',
                    $d['uptime_formatted'],
                    $d['restart_count'],
                    $d['health'] ?: 'ok',
                ];
            }

            $this->table(
                ['Slug', 'Tipe', 'Status', 'PID', 'Uptime', 'Restarts', 'Health'],
                $rows,
            );
        }

        $sys = $status['system'] ?? [];
        if (! empty($sys)) {
            $this->newLine();
            $this->line('<info>Ringkasan Sumber Daya Host:</info>');
            $this->line("  RAM Terpakai : {$sys['memory']['current_formatted']} (Puncak: {$sys['memory']['peak_formatted']}, Batas: {$sys['memory']['limit']})");
            $this->line("  Kapasitas Disk: {$sys['disk']['used_formatted']} terpakai dari {$sys['disk']['total_formatted']} ({$sys['disk']['used_percent']}%)");
            $this->line("  Platform OS  : {$sys['os_description']} | PHP {$sys['php_version']}");
        }

        $this->info('====================================================');

        return self::SUCCESS;
    }
}
