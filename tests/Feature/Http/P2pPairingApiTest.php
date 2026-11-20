<?php

namespace Tests\Feature\Http;

use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use ReflectionProperty;
use Tests\TestCase;

class P2pPairingApiTest extends TestCase
{
    use RefreshDatabase;

    private const HOST_ENDPOINT = '1111111111111111111111111111111111111111111111111111111111111111';

    private const CLIENT_ENDPOINT = '2222222222222222222222222222222222222222222222222222222222222222';

    private const CLIENT_CA = 'cccc3333cccc3333cccc3333cccc3333cccc3333cccc3333cccc3333cccc3333';

    protected function setUp(): void
    {
        parent::setUp();

        Cache::flush();
        config(['p2p.daemon_base' => 'http://p2pd.test']);
        (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);

        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'qrnonce123', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => self::HOST_ENDPOINT, 'nickname' => 'HostDesktop']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => true, 'ca_pubkey' => 'aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111']),
            'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
            'p2pd.test/crdt/contacts*' => Http::response(['ok' => true, 'contacts' => []]),
            'p2pd.test/lan/neighbors' => Http::response(['neighbors' => [
                ['endpoint_id' => self::CLIENT_ENDPOINT, 'name' => 'Staging Peer', 'last_seen' => 1731456000],
            ]]),
        ]);
    }

    public function test_api_create_pairing_session_succeeds(): void
    {
        $response = $this->postJson('/api/p2p/pairing/create', [
            'label' => 'Laptop Pairing',
        ]);

        $response->assertStatus(201)
            ->assertJsonStructure([
                'token',
                'pin',
                'qr_payload',
                'expires_in',
                'host' => [
                    'endpoint_id',
                    'name',
                    'ca_pubkey',
                    'label',
                ],
            ]);
    }

    public function test_api_show_pairing_session(): void
    {
        $createRes = $this->postJson('/api/p2p/pairing/create');
        $token = $createRes->json('token');

        $response = $this->getJson('/api/p2p/pairing/session/'.$token);

        $response->assertOk()
            ->assertJson([
                'token' => $token,
                'status' => 'pending',
            ]);

        // Missing session -> 404
        $notFound = $this->getJson('/api/p2p/pairing/session/non-existent-token');
        $notFound->assertStatus(404);
    }

    public function test_api_join_pairing_session_via_pin(): void
    {
        $createRes = $this->postJson('/api/p2p/pairing/create');
        $pin = $createRes->json('pin');
        $token = $createRes->json('token');

        $response = $this->postJson('/api/p2p/pairing/join', [
            'pin' => $pin,
            'endpoint_id' => self::CLIENT_ENDPOINT,
            'name' => 'MacBook Pro',
            'ca_pubkey' => self::CLIENT_CA,
        ]);

        $response->assertOk()
            ->assertJson([
                'token' => $token,
                'status' => 'requested',
                'client' => [
                    'endpoint_id' => self::CLIENT_ENDPOINT,
                    'name' => 'MacBook Pro',
                    'ca_pubkey' => self::CLIENT_CA,
                ],
            ]);
    }

    public function test_api_join_pairing_validation_fails_when_endpoint_id_invalid(): void
    {
        $createRes = $this->postJson('/api/p2p/pairing/create');
        $pin = $createRes->json('pin');

        $response = $this->postJson('/api/p2p/pairing/join', [
            'pin' => $pin,
            'endpoint_id' => 'bukan_hex_64',
        ]);

        $response->assertStatus(422)
            ->assertJsonValidationErrors(['endpoint_id']);
    }

    public function test_api_confirm_pairing_approve_and_reject(): void
    {
        // 1. Approve flow
        $createRes = $this->postJson('/api/p2p/pairing/create');
        $token = $createRes->json('token');

        $this->postJson('/api/p2p/pairing/join', [
            'token' => $token,
            'endpoint_id' => self::CLIENT_ENDPOINT,
            'name' => 'Test Client',
        ]);

        $approveRes = $this->postJson('/api/p2p/pairing/confirm', [
            'token' => $token,
            'approved' => true,
        ]);

        $approveRes->assertOk()
            ->assertJson([
                'token' => $token,
                'status' => 'approved',
            ]);

        // 2. Reject flow
        $createRes2 = $this->postJson('/api/p2p/pairing/create');
        $token2 = $createRes2->json('token');

        $this->postJson('/api/p2p/pairing/join', [
            'token' => $token2,
            'endpoint_id' => self::CLIENT_ENDPOINT,
        ]);

        $rejectRes = $this->postJson('/api/p2p/pairing/confirm', [
            'token' => $token2,
            'approved' => false,
        ]);

        $rejectRes->assertOk()
            ->assertJson([
                'token' => $token2,
                'status' => 'rejected',
            ]);
    }

    public function test_api_cancel_pairing_session(): void
    {
        $createRes = $this->postJson('/api/p2p/pairing/create');
        $token = $createRes->json('token');

        $cancelRes = $this->postJson('/api/p2p/pairing/cancel', [
            'token' => $token,
        ]);

        $cancelRes->assertOk()
            ->assertJson(['ok' => true]);

        // Session must now be 404
        $showRes = $this->getJson('/api/p2p/pairing/session/'.$token);
        $showRes->assertStatus(404);
    }

    public function test_api_lan_neighbors_endpoint(): void
    {
        $response = $this->getJson('/api/p2p/pairing/lan-neighbors');

        $response->assertOk()
            ->assertJsonStructure([
                'neighbors' => [
                    '*' => [
                        'endpoint_id',
                        'name',
                        'last_seen',
                        'is_contact',
                        'is_trusted',
                    ],
                ],
            ]);
    }
}
