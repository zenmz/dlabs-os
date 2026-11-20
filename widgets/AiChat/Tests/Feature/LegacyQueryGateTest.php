<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use App\Widgets\AiChat\Listeners\HandleAgentQuery;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Http;

const AICHAT_LEG_SELF = 'a4000000000000000000000000000000000000000000000000000000000000a4';
const AICHAT_LEG_MEMBER = 'b4000000000000000000000000000000000000000000000000000000000000b4';
const AICHAT_LEG_CONTACT = 'c4000000000000000000000000000000000000000000000000000000000000c4';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['agent_mesh.enabled' => true]);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AICHAT_LEG_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        'p2pd.test/crdt/contacts*' => Http::response(['contacts' => [
            ['endpoint_id' => AICHAT_LEG_MEMBER, 'nickname' => 'M'], ['endpoint_id' => AICHAT_LEG_CONTACT, 'nickname' => 'C'],
        ]]),
    ]);
    app(ProjectRoster::class)->receive(AICHAT_LEG_SELF, [
        'project_ref' => (new ProjectRef('tracker', 'p', AICHAT_LEG_SELF))->toArray(), 'version' => 1, 'title' => 'P',
        'repo_hint' => null, 'members' => [['endpoint_id' => AICHAT_LEG_SELF], ['endpoint_id' => AICHAT_LEG_MEMBER]],
    ]);
});

function aiChatLegFrame(string $type, string $sender, array $payload, string $id): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => $type, 'id' => $id, 'sender' => $sender, 'payload' => json_encode($payload),
    ]));
}

it('refuses a legacy query from a known contact without a shared project, without an AI session', function () {
    aiChatLegFrame('query', AICHAT_LEG_CONTACT, ['question' => 'hi', 'from' => AICHAT_LEG_CONTACT], 'q-1');

    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'reply'
        && $r['recipient'] === AICHAT_LEG_CONTACT && json_decode($r['payload'], true)['answer'] === HandleAgentQuery::REFUSED);
    Http::assertNotSent(fn (Request $r) => str_contains($r->url(), 'isolated-messages'));
    expect(AgentAuditEntry::where('kind', 'legacy_query')->where('reason', 'not_member')->count())->toBe(1);
});
