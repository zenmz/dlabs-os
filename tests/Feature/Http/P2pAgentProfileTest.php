<?php

use App\Models\Setting;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use Illuminate\Support\Facades\Http;

const P2P_TEST_SELF = 'aa000000000000000000000000000000000000000000000000000000000000aa';
const P2P_TEST_PEER = 'bb000000000000000000000000000000000000000000000000000000000000bb';

beforeEach(function () {
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    (new ReflectionProperty(P2pAgentService::class, 'selfIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
});

it('fetches the local agent profile with default values', function () {
    Setting::where('key', 'p2p_agent_profile')->delete();

    $this->getJson('/api/p2p/agent-profile')
        ->assertOk()
        ->assertJson([
            'name' => 'DLabs AI Assistant',
            'role' => 'general',
            'capabilities' => ['task_execution', 'code_review'],
        ]);
});

it('updates the local agent profile and stores it in settings', function () {
    $payload = [
        'name' => 'Antigravity Architect',
        'role' => 'architect',
        'capabilities' => ['system_design', 'code_review'],
        'bio' => 'Asisten perancang arsitektur P2P.',
    ];

    $this->putJson('/api/p2p/agent-profile', $payload)
        ->assertOk()
        ->assertJson($payload);

    $this->getJson('/api/p2p/agent-profile')
        ->assertOk()
        ->assertJson($payload);
});

it('fetches the peer agents list from daemon contacts', function () {
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => P2P_TEST_SELF]),
        'p2pd.test/crdt/contacts*' => Http::response([
            'contacts' => [
                [
                    'endpoint_id' => P2P_TEST_SELF,
                    'nickname' => 'SelfNode',
                ],
                [
                    'endpoint_id' => P2P_TEST_PEER,
                    'nickname' => 'PeerAlpha',
                    'local_name' => 'Rifan Peer',
                    'trusted' => true,
                    'stale' => false,
                ],
            ],
        ]),
    ]);

    $response = $this->getJson('/api/p2p/peer-agents');

    $response->assertOk()
        ->assertJsonCount(1)
        ->assertJsonPath('0.endpoint_id', P2P_TEST_PEER)
        ->assertJsonPath('0.peer_name', 'Rifan Peer')
        ->assertJsonPath('0.online', true);
});
