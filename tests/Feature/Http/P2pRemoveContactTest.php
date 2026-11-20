<?php

use App\Services\P2pService;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Http;

const P2P_RM_SELF = 'aa000000000000000000000000000000000000000000000000000000000000aa';
const P2P_RM_PEER = 'bb000000000000000000000000000000000000000000000000000000000000bb';

beforeEach(function () {
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => P2P_RM_SELF]),
        'p2pd.test/crdt/contacts/*' => Http::response(['ok' => true]),
    ]);
});

it('refuses to remove own contact with 422 without forwarding to the daemon', function () {
    $this->deleteJson('/api/p2p/contacts/'.P2P_RM_SELF)
        ->assertStatus(422)
        ->assertJsonPath('key', 'p2p.contact_self_removal');

    Http::assertNotSent(fn (Request $r) => $r->method() === 'DELETE');
});

it('removing another contact is still forwarded to the daemon', function () {
    $this->deleteJson('/api/p2p/contacts/'.P2P_RM_PEER)->assertOk();

    Http::assertSent(fn (Request $r) => $r->method() === 'DELETE' && str_ends_with($r->url(), '/crdt/contacts/'.P2P_RM_PEER));
});
