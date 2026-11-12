<?php

namespace Tests\Feature\System;

use App\Mcp\Tools\SystemHealthCheckTool;
use App\Mcp\Tools\SystemRestartDaemonTool;
use App\Services\System\DaemonHealthService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request;
use Tests\TestCase;

class SystemHealthApiTest extends TestCase
{
    use RefreshDatabase;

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

    public function test_api_daemons_list_sukses(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/healthz' => Http::response(['status' => 'ok', 'unit' => 1], 200),
            'http://127.0.0.1:3034/units' => Http::response([
                'unit' => [
                    [
                        'slug' => 'p2p',
                        'status' => 'running',
                        'pid' => 9999,
                        'uptime_detik' => 120,
                        'restart' => 0,
                        'sehat' => 'ok',
                        'dikelola' => true,
                        'tipe' => 'service',
                    ],
                ],
            ], 200),
        ]);

        $res = $this->withHeaders(['X-Requested-With' => 'XMLHttpRequest'])
            ->getJson('/api/workspace/system/daemons');

        $res->assertStatus(200)
            ->assertJsonPath('runner_online', true)
            ->assertJsonPath('summary.total', 1)
            ->assertJsonPath('summary.running', 1)
            ->assertJsonPath('daemons.0.slug', 'p2p');
    }

    public function test_api_daemon_detail_dan_logs(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/units/p2p' => Http::response([
                'slug' => 'p2p',
                'status' => 'running',
                'pid' => 9999,
            ], 200),
            'http://127.0.0.1:3034/units/p2p/riwayat*' => Http::response([
                'riwayat' => [],
            ], 200),
            'http://127.0.0.1:3034/units/p2p/logs*' => Http::response([
                'baris' => ['[p2p] listening on :3040', '[p2p] connected to relay'],
            ], 200),
        ]);

        $resDetail = $this->withHeaders(['X-Requested-With' => 'XMLHttpRequest'])
            ->getJson('/api/workspace/system/daemons/p2p');

        $resDetail->assertStatus(200)
            ->assertJsonPath('slug', 'p2p');

        $resLogs = $this->withHeaders(['X-Requested-With' => 'XMLHttpRequest'])
            ->getJson('/api/workspace/system/daemons/p2p/logs?tail=50');

        $resLogs->assertStatus(200)
            ->assertJsonPath('slug', 'p2p')
            ->assertJsonCount(2, 'lines');
    }

    public function test_api_daemon_action_restart(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/units/p2p/restart' => Http::response([
                'slug' => 'p2p',
                'status' => 'running',
                'pid' => 10001,
            ], 200),
        ]);

        $res = $this->withHeaders(['X-Requested-With' => 'XMLHttpRequest'])
            ->postJson('/api/workspace/system/daemons/p2p/action', [
                'action' => 'restart',
                'reason' => 'Pengujian API action',
            ]);

        $res->assertStatus(200)
            ->assertJsonPath('ok', true)
            ->assertJsonPath('result.slug', 'p2p');

        // Pastikan entri jejak audit tercatat di database
        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'daemon_restarted',
            'entity_type' => 'daemon',
            'entity_uuid' => 'p2p',
            'actor_type' => 'user',
        ]);
    }

    public function test_api_system_metrics(): void
    {
        $res = $this->withHeaders(['X-Requested-With' => 'XMLHttpRequest'])
            ->getJson('/api/workspace/system/metrics');

        $res->assertStatus(200)
            ->assertJsonStructure([
                'php_version',
                'os_family',
                'memory' => ['current_bytes', 'peak_bytes', 'limit'],
                'disk' => ['total_bytes', 'free_bytes', 'used_bytes', 'used_percent'],
            ]);
    }

    public function test_mcp_system_health_check_tool(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/healthz' => Http::response(['status' => 'ok', 'unit' => 1], 200),
            'http://127.0.0.1:3034/units' => Http::response([
                'unit' => [
                    ['slug' => 'p2p', 'status' => 'running', 'dikelola' => true],
                ],
            ], 200),
        ]);

        $tool = app(SystemHealthCheckTool::class);
        $res = $tool->handle(new Request(['filter' => 'running']));

        $content = json_decode((string) $res->content(), true);
        $this->assertTrue($content['runner_online']);
        $this->assertCount(1, $content['daemons']);
    }

    public function test_mcp_system_restart_daemon_tool(): void
    {
        Http::fake([
            'http://127.0.0.1:3034/units/p2p/restart' => Http::response([
                'slug' => 'p2p',
                'status' => 'running',
                'pid' => 10005,
            ], 200),
        ]);

        $tool = app(SystemRestartDaemonTool::class);
        $res = $tool->handle(new Request([
            'slug' => 'p2p',
            'reason' => 'AI self healing test',
        ]));

        $content = json_decode((string) $res->content(), true);
        $this->assertTrue($content['ok']);
        $this->assertSame('p2p', $content['slug']);

        $this->assertDatabaseHas('workspace_activities', [
            'activity_type' => 'daemon_restarted',
            'entity_type' => 'daemon',
            'entity_uuid' => 'p2p',
            'actor_type' => 'agent',
        ]);
    }
}
