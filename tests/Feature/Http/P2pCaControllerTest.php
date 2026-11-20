<?php

use App\Mcp\Tools\P2pCaStatusTool;
use App\Models\Setting;
use App\Services\P2pService;
use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request as McpRequest;

const CA_PUBKEY_TEST_A = '1111111111111111111111111111111111111111111111111111111111111111';
const CA_PUBKEY_TEST_B = '2222222222222222222222222222222222222222222222222222222222222222';
const MEMBER_ID_TEST = '3333333333333333333333333333333333333333333333333333333333333333';

beforeEach(function () {
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    config(['p2p.config_path' => tempnam(sys_get_temp_dir(), 'p2p_test_cfg')]);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
});

it('fetches CA status from the p2p daemon', function () {
    Http::fake([
        'p2pd.test/ca/status' => Http::response([
            'is_founder' => true,
            'ca_pubkey' => CA_PUBKEY_TEST_A,
            'has_member_cert' => true,
            'member_endpoint_id' => MEMBER_ID_TEST,
            'trusted_ca_pubkeys' => [CA_PUBKEY_TEST_A],
        ]),
    ]);

    $response = $this->getJson('/api/p2p/ca/status');

    $response->assertOk()
        ->assertJson([
            'is_founder' => true,
            'ca_pubkey' => CA_PUBKEY_TEST_A,
            'has_member_cert' => true,
            'member_endpoint_id' => MEMBER_ID_TEST,
            'trusted_ca_pubkeys' => [CA_PUBKEY_TEST_A],
        ]);
});

it('issues a membership certificate for a peer', function () {
    Http::fake([
        'p2pd.test/ca/issue' => Http::response([
            'cert' => [
                'payload' => [
                    'member_endpoint_id' => MEMBER_ID_TEST,
                    'issued_at' => 1731252000000,
                    'expires_at' => null,
                ],
                'signature' => 'abcdef123456',
                'ca_pubkey' => CA_PUBKEY_TEST_A,
            ],
        ]),
    ]);

    $response = $this->postJson('/api/p2p/ca/issue', [
        'member_endpoint_id' => MEMBER_ID_TEST,
    ]);

    $response->assertOk()
        ->assertJsonPath('cert.payload.member_endpoint_id', MEMBER_ID_TEST)
        ->assertJsonPath('cert.ca_pubkey', CA_PUBKEY_TEST_A);
});

it('refuses to issue a certificate when member_endpoint_id is invalid', function () {
    $this->postJson('/api/p2p/ca/issue', [
        'member_endpoint_id' => 'invalid-not-64-hex',
    ])->assertStatus(422);
});

it('imports a membership certificate into the daemon', function () {
    Http::fake([
        'p2pd.test/ca/import-cert' => Http::response(['ok' => true]),
    ]);

    $cert = [
        'payload' => [
            'member_endpoint_id' => MEMBER_ID_TEST,
            'issued_at' => 1731252000000,
            'expires_at' => null,
        ],
        'signature' => 'abcdef123456',
        'ca_pubkey' => CA_PUBKEY_TEST_A,
    ];

    $response = $this->postJson('/api/p2p/ca/import-cert', [
        'cert' => $cert,
    ]);

    $response->assertOk()->assertJson(['ok' => true]);
});

it('manages the trusted CA pubkey list (list, add, remove)', function () {
    Setting::where('key', 'p2p_config')->delete();

    // 1. Initial list
    $res = $this->getJson('/api/p2p/ca/trust');
    $res->assertOk()->assertJson(['trusted_ca_pubkeys' => []]);

    // 2. Add CA pubkey
    $addRes = $this->postJson('/api/p2p/ca/trust', [
        'ca_pubkey' => CA_PUBKEY_TEST_A,
    ]);
    $addRes->assertOk()->assertJson(['ok' => true]);

    $listRes2 = $this->getJson('/api/p2p/ca/trust');
    $listRes2->assertOk()->assertJson(['trusted_ca_pubkeys' => [CA_PUBKEY_TEST_A]]);

    // 3. Add second CA pubkey
    $this->postJson('/api/p2p/ca/trust', [
        'ca_pubkey' => CA_PUBKEY_TEST_B,
    ])->assertOk();

    // 4. Remove first CA pubkey
    $delRes = $this->deleteJson('/api/p2p/ca/trust/'.CA_PUBKEY_TEST_A);
    $delRes->assertOk()->assertJson(['ok' => true]);

    $finalRes = $this->getJson('/api/p2p/ca/trust');
    $finalRes->assertOk()->assertJson(['trusted_ca_pubkeys' => [CA_PUBKEY_TEST_B]]);
});

it('is reachable through the p2p.ca_status MCP tool', function () {
    Http::fake([
        'p2pd.test/ca/status' => Http::response([
            'is_founder' => true,
            'ca_pubkey' => CA_PUBKEY_TEST_A,
            'has_member_cert' => false,
            'trusted_ca_pubkeys' => [],
        ]),
    ]);

    $tool = app(P2pCaStatusTool::class);
    $response = $tool->handle(new McpRequest([]));

    $data = json_decode((string) $response->content(), true);
    expect($data['is_founder'])->toBeTrue();
    expect($data['ca_pubkey'])->toBe(CA_PUBKEY_TEST_A);
});
