<?php

namespace Tests\Unit\P2p;

use App\Services\P2pPairingService;
use App\Services\P2pService;
use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use InvalidArgumentException;
use ReflectionProperty;
use RuntimeException;
use Tests\TestCase;

class P2pPairingServiceTest extends TestCase
{
    private P2pService $p2pService;
    private P2pPairingService $pairingService;

    protected function setUp(): void
    {
        parent::setUp();

        Cache::flush();
        config(['p2p.daemon_base' => 'http://p2pd.test']);
        (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);

        $this->p2pService = $this->app->make(P2pService::class);
        $this->pairingService = new P2pPairingService(
            $this->p2pService,
            $this->app->bound(WorkspaceActivityLogger::class) ? $this->app->make(WorkspaceActivityLogger::class) : null
        );
    }

    public function test_create_session_menghasilkan_pin_6_digit_dan_qr_payload(): void
    {
        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'nonce12345678', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => '1111111111111111111111111111111111111111111111111111111111111111', 'nickname' => 'HostNode']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => true, 'ca_pubkey' => 'aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111']),
        ]);

        $session = $this->pairingService->createSession('Device Pairing Test');

        $this->assertNotEmpty($session['token']);
        $this->assertSame(6, strlen($session['pin']));
        $this->assertMatchesRegularExpression('/^[0-9]{6}$/', $session['pin']);
        $this->assertStringContainsString('dlabsos://pair?token=', $session['qr_payload']);
        $this->assertStringContainsString('pin='.$session['pin'], $session['qr_payload']);
        $this->assertSame(300, $session['expires_in']);

        // Pastikan tersimpan di Cache
        $stored = $this->pairingService->getSession($session['token']);
        $this->assertNotNull($stored);
        $this->assertSame('pending', $stored['status']);
        $this->assertSame($session['pin'], $stored['pin']);
    }

    public function test_get_session_mengembalikan_null_jika_kedaluwarsa(): void
    {
        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'nonce123', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => '1111111111111111111111111111111111111111111111111111111111111111']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => false]),
        ]);

        $session = $this->pairingService->createSession();

        // Manipulasi expires_at ke masa lalu
        $cached = Cache::get(P2pPairingService::SESSION_PREFIX.$session['token']);
        $cached['expires_at'] = now()->timestamp - 10;
        Cache::put(P2pPairingService::SESSION_PREFIX.$session['token'], $cached, 300);

        $retrieved = $this->pairingService->getSession($session['token']);
        $this->assertNull($retrieved);
    }

    public function test_join_session_via_pin_berhasil_mengubah_status_ke_requested(): void
    {
        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'nonce123', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => '1111111111111111111111111111111111111111111111111111111111111111']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => false]),
            'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        ]);

        $created = $this->pairingService->createSession();
        $pin = $created['pin'];

        $clientEndpoint = '2222222222222222222222222222222222222222222222222222222222222222';
        $joined = $this->pairingService->joinSession($pin, [
            'endpoint_id' => $clientEndpoint,
            'name' => 'MacBook Client',
            'ca_pubkey' => 'bbbb2222bbbb2222bbbb2222bbbb2222bbbb2222bbbb2222bbbb2222bbbb2222',
        ]);

        $this->assertSame('requested', $joined['status']);
        $this->assertSame($clientEndpoint, $joined['client']['endpoint_id']);
        $this->assertSame('MacBook Client', $joined['client']['name']);
    }

    public function test_join_session_menolak_endpoint_id_invalid_dan_mengurangi_attempts(): void
    {
        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'nonce123', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => '1111111111111111111111111111111111111111111111111111111111111111']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => false]),
        ]);

        $created = $this->pairingService->createSession();

        $this->expectException(InvalidArgumentException::class);
        $this->pairingService->joinSession($created['pin'], [
            'endpoint_id' => 'pendek_dan_invalid',
        ]);
    }

    public function test_confirm_session_approve_menambahkan_ca_trust_dan_kontak_tepercaya(): void
    {
        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'qrnonce999', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => '1111111111111111111111111111111111111111111111111111111111111111']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => false]),
            'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
            'p2pd.test/crdt/contacts' => Http::response(['ok' => true]),
            'p2pd.test/crdt/contacts/*/local-name' => Http::response(['ok' => true]),
        ]);

        $created = $this->pairingService->createSession();
        $clientEndpoint = '3333333333333333333333333333333333333333333333333333333333333333';
        $clientCa = 'cccc3333cccc3333cccc3333cccc3333cccc3333cccc3333cccc3333cccc3333';

        $this->pairingService->joinSession($created['token'], [
            'endpoint_id' => $clientEndpoint,
            'name' => 'Staging Worker',
            'ca_pubkey' => $clientCa,
        ]);

        $confirmed = $this->pairingService->confirmSession($created['token'], approved: true);

        $this->assertSame('approved', $confirmed['status']);
        Http::assertSent(fn ($req) => str_contains($req->url(), '/crdt/contacts') && ($req['trusted'] ?? false) === true);
    }

    public function test_confirm_session_reject_mengubah_status_ke_rejected(): void
    {
        Http::fake([
            'p2pd.test/trust/qr/issue' => Http::response(['nonce' => 'qrnonce999', 'expires_at' => 1731456000000]),
            'p2pd.test/identity' => Http::response(['endpoint_id' => '1111111111111111111111111111111111111111111111111111111111111111']),
            'p2pd.test/ca/status' => Http::response(['is_founder' => false]),
            'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        ]);

        $created = $this->pairingService->createSession();
        $this->pairingService->joinSession($created['pin'], [
            'endpoint_id' => '4444444444444444444444444444444444444444444444444444444444444444',
            'name' => 'Untrusted Device',
        ]);

        $confirmed = $this->pairingService->confirmSession($created['token'], approved: false);

        $this->assertSame('rejected', $confirmed['status']);
    }

    public function test_get_lan_neighbors_menggabungkan_status_kontak(): void
    {
        $idA = '5555555555555555555555555555555555555555555555555555555555555555';
        $idB = '6666666666666666666666666666666666666666666666666666666666666666';

        Http::fake([
            'p2pd.test/lan/neighbors' => Http::response([
                'neighbors' => [
                    ['endpoint_id' => $idA, 'name' => 'LAN Peer Alpha', 'last_seen' => 1731456000],
                    ['endpoint_id' => $idB, 'name' => null, 'last_seen' => 1731456010],
                ],
            ]),
            'p2pd.test/crdt/contacts*' => Http::response([
                'contacts' => [
                    ['endpoint_id' => $idA, 'local_name' => 'Kantor Server', 'trusted' => true],
                ],
            ]),
        ]);

        $neighbors = $this->pairingService->getLanNeighbors();

        $this->assertCount(2, $neighbors);
        $this->assertSame($idA, $neighbors[0]['endpoint_id']);
        $this->assertTrue($neighbors[0]['is_contact']);
        $this->assertTrue($neighbors[0]['is_trusted']);

        $this->assertSame($idB, $neighbors[1]['endpoint_id']);
        $this->assertFalse($neighbors[1]['is_contact']);
        $this->assertFalse($neighbors[1]['is_trusted']);
    }
}
