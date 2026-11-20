<?php

namespace App\Console\Commands;

use App\Services\System\DaemonHealthService;
use Illuminate\Console\Command;

class RunnerStatusCommand extends Command
{
    protected $signature = 'runner:status
        {--json : Output as JSON}';

    protected $description = 'Show the operational status of all background daemons (drunnerd)';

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
            $this->line('Note         : <fg=yellow>'.$status['message'].'</>');
        }

        $this->newLine();

        if (empty($status['daemons'])) {
            $this->warn('No daemon units reported active.');
        } else {
            $rows = [];
            foreach ($status['daemons'] as $d) {
                $statusColor = $d['is_running'] ? 'green' : ($d['is_failed'] ? 'red' : 'yellow');
                $rows[] = [
                    $d['slug'],
                    $d['kind'],
                    "<fg={$statusColor}>".strtoupper($d['status']).'</>',
                    $d['pid'] ?? '-',
                    $d['uptime_formatted'],
                    $d['restart_count'],
                    $d['health'] ?: 'ok',
                ];
            }

            $this->table(
                ['Slug', 'Type', 'Status', 'PID', 'Uptime', 'Restarts', 'Health'],
                $rows,
            );
        }

        $sys = $status['system'] ?? [];
        if (! empty($sys)) {
            $this->newLine();
            $this->line('<info>Host Resource Summary:</info>');
            $this->line("  RAM Used     : {$sys['memory']['current_formatted']} (Peak: {$sys['memory']['peak_formatted']}, Limit: {$sys['memory']['limit']})");
            $this->line("  Disk Capacity: {$sys['disk']['used_formatted']} used of {$sys['disk']['total_formatted']} ({$sys['disk']['used_percent']}%)");
            $this->line("  Platform OS  : {$sys['os_description']} | PHP {$sys['php_version']}");
        }

        $this->info('====================================================');

        return self::SUCCESS;
    }
}
