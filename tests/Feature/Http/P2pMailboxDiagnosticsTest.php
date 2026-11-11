<?php

use App\Mcp\Tools\P2pMailboxDiagnosticsTool;
use App\Services\P2pService;
use Illuminate\Support\Facades\File;
use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request as McpRequest;

beforeEach(function () {
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    $testDir = sys_get_temp_dir().'/p2p_mailbox_test_'.uniqid();
    File::makeDirectory($testDir.'/mailbox', 0755, true);
    File::makeDirectory($testDir.'/mailbox_inbox', 0755, true);
    config(['p2p.config_path' => $testDir.'/config.json']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
});

it('mengambil metrik diagnostik mailbox melalui GET /api/p2p/mailbox/diagnostics', function () {
    Http::fake([
        'p2pd.test/mailbox/status' => Http::response([
            'count' => 3,
            'inbox_pending' => 2,
        ]),
    ]);

    $baseDir = dirname(config('p2p.config_path'));
    File::put($baseDir.'/mailbox/msg1.json', json_encode([
        'wire' => ['app' => 'dagent', 'timestamp' => 1731252000000],
    ]));
    File::put($baseDir.'/mailbox_inbox/in1.json', json_encode([
        'app' => 'dchat',
        'received_at' => 1731252000000,
    ]));

    $response = $this->getJson('/api/p2p/mailbox/diagnostics');

    $response->assertOk()
        ->assertJsonPath('outbox_count', 3)
        ->assertJsonPath('inbox_pending', 2)
        ->assertJsonPath('total_pending', 5)
        ->assertJsonPath('health', 'healthy')
        ->assertJsonPath('app_distribution.dagent', 1)
        ->assertJsonPath('app_distribution.dchat', 1);
});

it('menjalankan kompaksi antrean mailbox via POST /api/p2p/mailbox/compact', function () {
    $baseDir = dirname(config('p2p.config_path'));
    $nowMs = (int) (microtime(true) * 1000);

    // Berkas kadaluarsa
    File::put($baseDir.'/mailbox/expired.json', json_encode([
        'expires_at' => $nowMs - 10000,
        'wire' => ['app' => 'dagent'],
    ]));

    // Berkas aktif
    File::put($baseDir.'/mailbox/active.json', json_encode([
        'expires_at' => $nowMs + 100000,
        'wire' => ['app' => 'dagent'],
    ]));

    // 1. Dry run
    $dryRes = $this->postJson('/api/p2p/mailbox/compact', [
        'dry_run' => true,
    ]);

    $dryRes->assertOk()
        ->assertJsonPath('dry_run', true)
        ->assertJsonPath('files_removed', 1);

    expect(File::exists($baseDir.'/mailbox/expired.json'))->toBeTrue();

    // 2. Live compact
    $liveRes = $this->postJson('/api/p2p/mailbox/compact', [
        'dry_run' => false,
    ]);

    $liveRes->assertOk()
        ->assertJsonPath('dry_run', false)
        ->assertJsonPath('files_removed', 1)
        ->assertJsonPath('remaining_outbox', 1);

    expect(File::exists($baseDir.'/mailbox/expired.json'))->toBeFalse();
    expect(File::exists($baseDir.'/mailbox/active.json'))->toBeTrue();
});

it('menjalankan perintah artisan p2p:mailbox-compact', function () {
    $this->artisan('p2p:mailbox-compact', ['--dry-run' => true])
        ->assertSuccessful();

    $this->artisan('p2p:mailbox-compact', ['--max-age-hours' => 24])
        ->assertSuccessful();
});

it('dapat diakses melalui MCP Tool p2p.mailbox_diagnostics', function () {
    Http::fake([
        'p2pd.test/mailbox/status' => Http::response([
            'count' => 1,
            'inbox_pending' => 0,
        ]),
    ]);

    $tool = app(P2pMailboxDiagnosticsTool::class);
    $response = $tool->handle(new McpRequest([]));

    $data = json_decode((string) $response->content(), true);
    expect($data['outbox_count'])->toBe(1);
    expect($data['health'])->toBe('healthy');
});
