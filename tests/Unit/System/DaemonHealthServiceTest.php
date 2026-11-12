<?php

namespace Tests\Unit\System;

use App\Services\System\DaemonHealthService;
use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Support\Facades\Http;
use Tests\TestCase;

class DaemonHealthServiceTest extends TestCase
{
    private string $tempToken;

    protected function setUp(): void
    {
        parent::setUp();

        $this->tempToken = sys_get_temp_dir().'/drunner-test-token-'.uniqid();
        file_put_contents($this->tempToken, 'valid-token-32-chars-long-abc1234');
        config([
            'services.drunner.token_path' => $this->tempToken,
            'services.drunner.url' => 'http://127.0.0.1:3034',
        ]);
    }

    protected function tearDown(): void
    {
        @unlink($this->tempToken);
        parent::tearDown();
    }

    public function test_get_daemons_status_saat_runner_online(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/healthz' => Http::response(['status' => 'ok', 'unit' => 2], 200),
            'http://127.0.0.1:3034/units' => Http::response([
                'unit' => [
                    [
                        'slug' => 'p2p',
                        'status' => 'running',
                        'pid' => 1234,
                        'uptime_detik' => 3600,
                        'restart' => 0,
                        'sehat' => 'ok',
                        'dikelola' => true,
                        'tipe' => 'service',
                    ],
                    [
                        'slug' => 'aichat',
                        'status' => 'dead',
                        'pid' => null,
                        'uptime_detik' => 0,
                        'restart' => 2,
                        'sehat' => 'failing',
                        'dikelola' => true,
                        'tipe' => 'service',
                    ],
                ],
            ], 200),
        ]);

        $service = new DaemonHealthService();
        $status = $service->getDaemonsStatus();

        $this->assertTrue($status['runner_online']);
        $this->assertTrue($status['runner_installed']);
        $this->assertSame(2, $status['summary']['total']);
        $this->assertSame(1, $status['summary']['running']);
        $this->assertSame(1, $status['summary']['failed']);

        $slugs = collect($status['daemons'])->pluck('slug')->all();
        $this->assertContains('p2p', $slugs);
        $this->assertContains('aichat', $slugs);
    }

    public function test_get_daemons_status_graceful_saat_runner_offline(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/healthz' => Http::response(null, 500),
        ]);

        $service = new DaemonHealthService();
        $status = $service->getDaemonsStatus();

        $this->assertFalse($status['runner_online']);
        $this->assertSame(0, $status['summary']['total']);
        $this->assertEmpty($status['daemons']);
        $this->assertArrayHasKey('system', $status);
        $this->assertArrayHasKey('memory', $status['system']);
        $this->assertArrayHasKey('disk', $status['system']);
    }

    public function test_restart_daemon_memanggil_action_dan_mencatat_audit_log(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/units/p2p/restart' => Http::response([
                'slug' => 'p2p',
                'status' => 'running',
                'pid' => 5678,
            ], 200),
        ]);

        $loggerMock = $this->createMock(WorkspaceActivityLogger::class);
        $loggerMock->expects($this->once())
            ->method('log')
            ->with(
                $this->equalTo('daemon_restarted'),
                $this->equalTo('daemon'),
                $this->isNull(),
                $this->equalTo('p2p'),
                $this->equalTo('agent'),
                $this->equalTo('AI Self-Healer'),
                $this->stringContains('p2p'),
                $this->callback(fn ($details) => ($details['slug'] ?? '') === 'p2p'),
                $this->equalTo('warning'),
            );

        $service = new DaemonHealthService($loggerMock);
        $res = $service->restartDaemon('p2p', 'Memory leak recovery', 'agent', 'AI Self-Healer');

        $this->assertSame('p2p', $res['slug']);
        $this->assertSame(5678, $res['pid']);
    }

    public function test_system_metrics_kalkulasi(): void
    {
        $service = new DaemonHealthService();
        $metrics = $service->getSystemMetrics();

        $this->assertArrayHasKey('php_version', $metrics);
        $this->assertArrayHasKey('os_family', $metrics);
        $this->assertArrayHasKey('memory', $metrics);
        $this->assertArrayHasKey('disk', $metrics);

        $this->assertGreaterThan(0, $metrics['memory']['current_bytes']);
        $this->assertGreaterThan(0, $metrics['disk']['total_bytes']);
    }
}
