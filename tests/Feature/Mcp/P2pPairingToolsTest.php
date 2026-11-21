<?php

namespace Tests\Feature\Mcp;

use App\AgentMesh\Contracts\TurnTaint;
use App\Mcp\Tools\P2pConnectPairingTool;
use App\Mcp\Tools\P2pCreatePairingCodeTool;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request as McpRequest;
use ReflectionProperty;
use Tests\TestCase;

class P2pPairingToolsTest extends TestCase
{
    use RefreshDatabase;

    private const HOST_ENDPOINT = '1111111111111111111111111111111111111111111111111111111111111111';

    private const CLIENT_ENDPOINT = '2222222222222222222222222222222222222222222222222222222222222222';

    protected function setUp(): void
    {
        parent::setUp();
        // these tools refuse from a chat that holds member data; here the caller is a clean session
        $this->app->instance(TurnTaint::class, new class implements TurnTaint
        {
            public function tracked(): bool
            {
                return true;
            }

            public function tainted(): bool
            {
                return false;
            }

            public function markTainted(): void {}
        });

        Cache::flush();
        config(['p2p.daemon_base' => 'http://p2pd.test']);
        (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);

        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'qrnonce789', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => self::HOST_ENDPOINT, 'nickname' => 'AgentHost']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => true, 'ca_pubkey' => 'aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111']),
            'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        ]);
    }

    public function test_mcp_p2p_create_pairing_code_tool(): void
    {
        $tool = app(P2pCreatePairingCodeTool::class);
        $res = $tool->handle(new McpRequest(['label' => 'Subagent Pair']));

        $content = json_decode((string) $res->content(), true);

        $this->assertTrue($content['success']);
        $this->assertNotEmpty($content['token']);
        $this->assertSame(6, strlen($content['pin']));
        $this->assertStringContainsString('dlabsos://pair?', $content['qr_payload']);
        $this->assertSame(300, $content['expires_in_seconds']);
    }

    public function test_mcp_p2p_connect_pairing_tool(): void
    {
        // 1. Host creates code
        $createTool = app(P2pCreatePairingCodeTool::class);
        $createRes = $createTool->handle(new McpRequest(['label' => 'Primary Host']));
        $created = json_decode((string) $createRes->content(), true);
        $pin = $created['pin'];

        // 2. Client uses connect tool
        $connectTool = app(P2pConnectPairingTool::class);
        $connectRes = $connectTool->handle(new McpRequest([
            'pin_or_token' => $pin,
            'device_name' => 'Secondary Agent',
        ]));

        $content = json_decode((string) $connectRes->content(), true);

        $this->assertTrue($content['success']);
        $this->assertSame('requested', $content['status']);
        $this->assertSame($created['token'], $content['token']);
    }
}
