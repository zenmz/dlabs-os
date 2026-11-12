<?php

namespace App\Services\System;

use App\Services\Workspace\WorkspaceActivityLogger;
use App\Support\Runner;
use InvalidArgumentException;
use RuntimeException;
use Throwable;

/**
 * Service pemantau kesehatan daemon latar belakang (drunnerd) dan metrik sistem host Core.
 *
 * WHY: Memberikan satu antarmuka diagnostik terpadu bagi UI Desktop dan agen AI MCP
 * untuk memantau status daemon, utilisasi memori/disk, serta memicu self-healing otonom
 * dengan pencatatan jejak audit (audit trail) otomatis.
 */
class DaemonHealthService
{
    public function __construct(
        private ?WorkspaceActivityLogger $logger = null,
    ) {
        $this->logger = $logger ?? (app()->bound(WorkspaceActivityLogger::class) ? app(WorkspaceActivityLogger::class) : null);
    }

    /**
     * Dapatkan status operasional seluruh daemon dan ringkasan metrik host.
     *
     * @return array<string, mixed>
     */
    public function getDaemonsStatus(): array
    {
        $runnerInstalled = Runner::terpasang();
        $healthz = Runner::healthz();
        $isOnline = (bool) ($healthz['ok'] ?? false);

        $systemMetrics = $this->getSystemMetrics();

        if (! $isOnline) {
            return [
                'runner_installed' => $runnerInstalled,
                'runner_online' => false,
                'runner_url' => Runner::base(),
                'summary' => [
                    'total' => 0,
                    'running' => 0,
                    'failed' => 0,
                    'stopped' => 0,
                ],
                'daemons' => [],
                'system' => $systemMetrics,
                'message' => $runnerInstalled
                    ? 'drunnerd terpasang namun belum merespons di '.Runner::base()
                    : 'drunnerd belum terpasang di instalasi ini (jalankan php artisan runner:install)',
            ];
        }

        try {
            $rawUnits = Runner::units();
        } catch (Throwable $e) {
            return [
                'runner_installed' => $runnerInstalled,
                'runner_online' => false,
                'runner_url' => Runner::base(),
                'summary' => ['total' => 0, 'running' => 0, 'failed' => 0, 'stopped' => 0],
                'daemons' => [],
                'system' => $systemMetrics,
                'message' => 'Gagal membaca daftar unit dari drunnerd: '.$e->getMessage(),
            ];
        }

        $formatted = [];
        $runningCount = 0;
        $failedCount = 0;
        $stoppedCount = 0;

        foreach ($rawUnits as $unit) {
            $status = (string) ($unit['status'] ?? 'unknown');
            $isRunning = in_array(strtolower($status), ['running', 'jalan', 'up'], true);
            $isFailed = in_array(strtolower($status), ['failed', 'dead', 'mati', 'backoff'], true);

            if ($isRunning) {
                $runningCount++;
            } elseif ($isFailed) {
                $failedCount++;
            } else {
                $stoppedCount++;
            }

            $formatted[] = [
                'slug' => $unit['slug'] ?? 'unknown',
                'status' => $status,
                'is_running' => $isRunning,
                'is_failed' => $isFailed,
                'pid' => $unit['pid'] ?? null,
                'uptime_seconds' => $unit['uptime_detik'] ?? 0,
                'uptime_formatted' => $this->formatUptime((int) ($unit['uptime_detik'] ?? 0)),
                'restart_count' => (int) ($unit['restart'] ?? 0),
                'health' => $unit['sehat'] ?? 'unknown',
                'managed' => (bool) ($unit['dikelola'] ?? true),
                'kind' => $unit['tipe'] ?? 'service',
                'program' => $unit['program'] ?? [],
                'schedule' => $unit['jadwal'] ?? null,
                'last_run' => $unit['run_terakhir'] ?? null,
            ];
        }

        return [
            'runner_installed' => $runnerInstalled,
            'runner_online' => true,
            'runner_url' => Runner::base(),
            'summary' => [
                'total' => count($formatted),
                'running' => $runningCount,
                'failed' => $failedCount,
                'stopped' => $stoppedCount,
            ],
            'daemons' => $formatted,
            'system' => $systemMetrics,
        ];
    }

    /**
     * Dapatkan detail satu daemon beserta riwayat eksekusinya.
     *
     * @return array<string, mixed>|null
     */
    public function getDaemonDetail(string $slug): ?array
    {
        $unit = Runner::unit($slug);
        if ($unit === null) {
            return null;
        }

        $history = [];
        try {
            $history = Runner::history($slug, 15);
        } catch (Throwable) {
            // Biarkan history kosong jika gagal diambil
        }

        $unit['uptime_formatted'] = $this->formatUptime((int) ($unit['uptime_detik'] ?? 0));
        $unit['riwayat'] = $history;

        return $unit;
    }

    /**
     * Ambil baris log terbaru milik daemon tertentu.
     *
     * @return array<int, string>
     */
    public function getDaemonLogs(string $slug, int $tail = 200): array
    {
        return Runner::logs($slug, $tail);
    }

    /**
     * Jalankan aksi kendali (restart, start, stop) terhadap unit daemon.
     *
     * @return array<string, mixed>
     */
    public function executeAction(
        string $slug,
        string $action,
        ?string $reason = null,
        string $actorType = 'user',
        ?string $actorName = null,
    ): array {
        $allowed = ['start', 'stop', 'restart', 'run'];
        if (! in_array($action, $allowed, true)) {
            throw new InvalidArgumentException("Aksi tidak didukung: {$action}. Pilihan: ".implode(', ', $allowed));
        }

        $result = Runner::action($slug, $action);

        // Catat jejak audit aktivitas
        if ($this->logger !== null) {
            $actorLabel = $actorName ?? ($actorType === 'agent' ? 'AI Assistant' : 'Current User');
            $summary = "Daemon {$slug} menerima perintah '{$action}' dari {$actorLabel}".($reason ? " (Alasan: {$reason})" : '');

            $this->logger->log(
                activityType: "daemon_{$action}ed",
                entityType: 'daemon',
                entityId: null,
                entityUuid: $slug,
                actorType: $actorType,
                actorName: $actorLabel,
                summary: $summary,
                details: [
                    'slug' => $slug,
                    'action' => $action,
                    'reason' => $reason,
                    'status_after' => $result['status'] ?? 'unknown',
                    'pid_after' => $result['pid'] ?? null,
                ],
                severity: $action === 'restart' || $action === 'stop' ? 'warning' : 'info',
            );
        }

        return $result;
    }

    /**
     * Shortcut untuk restart daemon (lazim dipakai agen AI self-healing).
     *
     * @return array<string, mixed>
     */
    public function restartDaemon(
        string $slug,
        ?string $reason = null,
        string $actorType = 'user',
        ?string $actorName = null,
    ): array {
        return $this->executeAction($slug, 'restart', $reason, $actorType, $actorName);
    }

    /**
     * Dapatkan metrik kapasitas resource host server (RAM, disk, load).
     *
     * @return array<string, mixed>
     */
    public function getSystemMetrics(): array
    {
        $base = base_path();
        $totalDisk = @disk_total_space($base) ?: 0;
        $freeDisk = @disk_free_space($base) ?: 0;
        $usedDisk = max(0, $totalDisk - $freeDisk);
        $diskPercent = $totalDisk > 0 ? round(($usedDisk / $totalDisk) * 100, 1) : 0;

        $memUsage = memory_get_usage(true);
        $memPeak = memory_get_peak_usage(true);
        $memLimit = ini_get('memory_limit');

        $loadAvg = function_exists('sys_getloadavg') ? @sys_getloadavg() : null;

        return [
            'php_version' => PHP_VERSION,
            'os_family' => PHP_OS_FAMILY,
            'os_description' => php_uname('s').' '.php_uname('r').' ('.php_uname('m').')',
            'server_time' => now()->toIso8601String(),
            'memory' => [
                'current_bytes' => $memUsage,
                'current_formatted' => round($memUsage / (1024 * 1024), 2).' MB',
                'peak_bytes' => $memPeak,
                'peak_formatted' => round($memPeak / (1024 * 1024), 2).' MB',
                'limit' => $memLimit,
            ],
            'disk' => [
                'total_bytes' => $totalDisk,
                'total_formatted' => round($totalDisk / (1024 * 1024 * 1024), 2).' GB',
                'free_bytes' => $freeDisk,
                'free_formatted' => round($freeDisk / (1024 * 1024 * 1024), 2).' GB',
                'used_bytes' => $usedDisk,
                'used_formatted' => round($usedDisk / (1024 * 1024 * 1024), 2).' GB',
                'used_percent' => $diskPercent,
            ],
            'load_average' => is_array($loadAvg) ? array_map(fn ($n) => round($n, 2), $loadAvg) : null,
        ];
    }

    private function formatUptime(int $seconds): string
    {
        if ($seconds < 60) {
            return "{$seconds}d";
        }
        if ($seconds < 3600) {
            $m = floor($seconds / 60);
            $s = $seconds % 60;

            return "{$m}m {$s}d";
        }
        $h = floor($seconds / 3600);
        $m = floor(($seconds % 3600) / 60);

        return "{$h}j {$m}m";
    }
}
