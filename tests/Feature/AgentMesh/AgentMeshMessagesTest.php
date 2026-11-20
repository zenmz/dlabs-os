<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Mesh\AgentCardAnnouncer;
use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_MSG_SELF = 'a2000000000000000000000000000000000000000000000000000000000000a2';
const AGENT_MESH_MSG_PEER = 'b2000000000000000000000000000000000000000000000000000000000000b2';
const AGENT_MESH_MSG_STRANGER = 'c2000000000000000000000000000000000000000000000000000000000000c2';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_MSG_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);
});

function agentMeshMsgProject(): ProjectRef
{
    return new ProjectRef('tracker', 'p-1', AGENT_MESH_MSG_PEER);
}

function agentMeshMsgFrame(string $type, string $sender, mixed $payload, string $id = 'm-1'): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => $type, 'id' => $id, 'sender' => $sender,
        'payload' => is_string($payload) ? $payload : json_encode($payload),
    ]));
}

function agentMeshMsgShare(): void
{
    app(ProjectRoster::class)->receive(AGENT_MESH_MSG_PEER, [
        'project_ref' => agentMeshMsgProject()->toArray(), 'version' => 1, 'title' => 'P',
        'repo_hint' => null, 'members' => [['endpoint_id' => AGENT_MESH_MSG_SELF], ['endpoint_id' => AGENT_MESH_MSG_PEER]],
    ]);
}

function agentMeshMsgCard(): void
{
    agentMeshMsgFrame('agent.card', AGENT_MESH_MSG_PEER, [
        'agent' => 'tracker',
        'capabilities' => [
            ['id' => 'tracker.member_activity', 'mode' => 'read', 'model' => true],
            ['id' => 'tracker.plant', 'mode' => 'action', 'model' => false],
        ],
    ], 'card-1');
}

it('returns a corr_id at once without waiting for the peer', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();

    $result = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'What this week?');

    expect($result->status)->toBe('pending')
        ->and(AgentOutbound::find($result->corrId)->status)->toBe('pending');
    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send')
        && $r['type'] === 'agent.ask' && $r['id'] === 'ask:'.$result->corrId
        && json_decode($r['payload'], true)['corr_id'] === $result->corrId);
});

it('answers unavailable locally and sends nothing when the peer card lacks the capability', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();

    $result = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'code.activity', agentMeshMsgProject(), 'Commits?');

    expect($result->status)->toBe('unavailable');
    Http::assertNotSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] !== 'agent.card');
});

it('treats an action requested through ask as unavailable', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();

    expect(app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.plant', agentMeshMsgProject(), 'x')->status)->toBe('unavailable');
});

it('records an answer once and dispatches AgentResultReceived once', function () {
    Event::fake([AgentResultReceived::class]);
    agentMeshMsgShare();
    agentMeshMsgCard();
    $ask = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');

    $answer = ['corr_id' => $ask->corrId, 'status' => 'answered', 'text' => 'Rifan works on X', 'sources' => ['tracker']];
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, $answer, 'a-1');
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, $answer, 'a-2');

    expect(AgentOutbound::find($ask->corrId)->result['text'])->toBe('Rifan works on X');
    Event::assertDispatchedTimes(AgentResultReceived::class, 1);
});

it('drops an answer with an unknown corr_id or from another sender', function () {
    Event::fake([AgentResultReceived::class]);
    agentMeshMsgShare();
    agentMeshMsgCard();
    $ask = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');

    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => 'nope', 'status' => 'answered', 'text' => 'x'], 'a-1');
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_STRANGER, ['corr_id' => $ask->corrId, 'status' => 'answered', 'text' => 'x'], 'a-2');

    expect(AgentOutbound::find($ask->corrId)->status)->toBe('pending');
    Event::assertNotDispatched(AgentResultReceived::class);
});

it('keeps an action pending through pending_approval and completes on the action result', function () {
    Event::fake([AgentResultReceived::class]);
    agentMeshMsgShare();
    agentMeshMsgCard();
    $req = app(AgentMeshClient::class)->requestAction(AGENT_MESH_MSG_PEER, 'tracker.plant', agentMeshMsgProject(), ['n' => 1]);

    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $req->corrId, 'status' => 'pending_approval', 'text' => ''], 'a-1');
    expect(AgentOutbound::find($req->corrId)->status)->toBe('pending_approval');
    Event::assertNotDispatched(AgentResultReceived::class);

    agentMeshMsgFrame('agent.action_result', AGENT_MESH_MSG_PEER, [
        'corr_id' => $req->corrId, 'status' => 'rejected', 'reason' => 'owner_rejected', 'summary' => 'no',
    ], 'r-1');
    Event::assertDispatched(AgentResultReceived::class, fn ($e) => $e->status === 'rejected' && $e->reason === 'owner_rejected');
});

it('drops a reply whose reason is not one of the fixed codes', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    $ask = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');

    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $ask->corrId, 'status' => 'denied', 'reason' => 'because'], 'a-1');

    expect(AgentOutbound::find($ask->corrId)->status)->toBe('pending');
});

it('ignores cards from a contact without a shared project', function () {
    agentMeshMsgFrame('agent.card', AGENT_MESH_MSG_STRANGER, ['agent' => 'x', 'capabilities' => [['id' => 'x.y', 'mode' => 'read', 'model' => false]]]);

    expect(app(PeerCards::class)->of(AGENT_MESH_MSG_STRANGER))->toBe([])
        ->and(AgentAuditEntry::where('kind', 'card')->where('reason', 'not_member')->count())->toBe(1);
});

it('removes a peer agent whose card arrives with no capabilities', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    agentMeshMsgFrame('agent.card', AGENT_MESH_MSG_PEER, ['agent' => 'tracker', 'capabilities' => []], 'card-2');

    expect(app(PeerCards::class)->find(AGENT_MESH_MSG_PEER, 'tracker.member_activity'))->toBeNull();
});

it('drops a malformed card without throwing', function () {
    agentMeshMsgShare();
    agentMeshMsgFrame('agent.card', AGENT_MESH_MSG_PEER, ['agent' => ['x'], 'capabilities' => 'no'], 'card-bad');

    expect(AgentAuditEntry::where('kind', 'card')->where('summary', 'malformed')->count())->toBe(1);
});

it('announces cards to members of shared projects only, with mode and model flags', function () {
    app(AgentRegistry::class)->register(new AgentCard('code', 'Code', [
        new Capability('code.activity', 'read', true, 'x', [], fn () => []),
    ]));
    agentMeshMsgShare();

    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.card'
        && $r['recipient'] === AGENT_MESH_MSG_PEER
        && json_decode($r['payload'], true) === ['agent' => 'code', 'capabilities' => [['id' => 'code.activity', 'mode' => 'read', 'model' => true]]]);
    Http::assertNotSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['recipient'] === AGENT_MESH_MSG_STRANGER);
});

it('records the announced state only on a full announce, and tombstones a removed agent even on a subset announce', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('code', 'Code', [new Capability('code.activity', 'read', true, 'x', [], fn () => [])]));
    agentMeshMsgShare();
    $announcer = app(AgentCardAnnouncer::class);
    expect($announcer->announceIfChanged())->toBeTrue()
        ->and($announcer->announceIfChanged())->toBeFalse();

    app()->instance(AgentRegistry::class, new AgentRegistry);
    app()->forgetInstance(AgentCardAnnouncer::class);
    $announcer = app(AgentCardAnnouncer::class);
    $announcer->announceTo([AGENT_MESH_MSG_PEER]);

    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.card'
        && json_decode($r['payload'], true) === ['agent' => 'code', 'capabilities' => []]);
    expect($announcer->announceIfChanged())->toBeTrue()
        ->and($announcer->announceIfChanged())->toBeFalse();
});

it('audits malformed and unmatched replies', function () {
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, '{bad', 'a-bad');
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => 'unknown-corr', 'status' => 'answered', 'text' => 'x'], 'a-unk');

    expect(AgentAuditEntry::where('kind', 'reply')->where('summary', 'malformed')->value('message_id'))->toBe('dagent:a-bad')
        ->and(AgentAuditEntry::where('kind', 'reply')->where('summary', 'unmatched')->count())->toBe(1);
});

it('keeps exactly-once delivery when a package listener throws', function () {
    Event::listen(AgentResultReceived::class, fn () => throw new RuntimeException('package bug'));
    agentMeshMsgShare();
    agentMeshMsgCard();
    $ask = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');

    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $ask->corrId, 'status' => 'answered', 'text' => 'ok'], 'a-1');

    expect(AgentOutbound::find($ask->corrId)->answered_at)->not->toBeNull();
});

it('accepts pending_approval only for action requests', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    $ask = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');

    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $ask->corrId, 'status' => 'pending_approval', 'text' => ''], 'a-1');

    expect(AgentOutbound::find($ask->corrId)->status)->toBe('pending');
});

it('drops an answer with too many or too long sources', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    $ask = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');

    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $ask->corrId, 'status' => 'answered', 'text' => 'x', 'sources' => array_fill(0, 21, 's')], 'a-1');
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $ask->corrId, 'status' => 'answered', 'text' => 'x', 'sources' => [str_repeat('s', 501)]], 'a-2');

    expect(AgentOutbound::find($ask->corrId)->status)->toBe('pending');
});

it('caps the number of agents stored per peer', function () {
    agentMeshMsgShare();
    foreach (range(1, 33) as $i) {
        agentMeshMsgFrame('agent.card', AGENT_MESH_MSG_PEER, ['agent' => 'a'.$i, 'capabilities' => [['id' => 'a'.$i.'.x', 'mode' => 'read', 'model' => false]]], 'card-'.$i);
    }

    expect(app(PeerCards::class)->of(AGENT_MESH_MSG_PEER))->toHaveCount(PeerCards::MAX_AGENTS_PER_PEER);
});

it('forgets the cards of a peer that no longer shares any project', function () {
    $creator = str_repeat('e', 64);
    $project = new ProjectRef('tracker', 'p-2', $creator);
    $roster = fn (int $version, array $ids) => app(ProjectRoster::class)->receive($creator, [
        'project_ref' => $project->toArray(), 'version' => $version, 'title' => 'Q', 'repo_hint' => null,
        'members' => array_map(fn ($id) => ['endpoint_id' => $id], $ids),
    ]);
    $roster(1, [AGENT_MESH_MSG_SELF, AGENT_MESH_MSG_PEER]);
    agentMeshMsgCard();
    expect(app(PeerCards::class)->of(AGENT_MESH_MSG_PEER))->not->toBe([]);

    $roster(2, [AGENT_MESH_MSG_SELF]);
    expect(app(PeerCards::class)->of(AGENT_MESH_MSG_PEER))->toBe([]);
});

it('stores answer data on the outbound row and exposes it in AgentResultReceived, dropping a list or oversized data', function () {
    Event::fake([AgentResultReceived::class]);
    agentMeshMsgShare();
    agentMeshMsgCard();
    $client = app(AgentMeshClient::class);
    $ok = $client->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');
    $list = $client->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');
    $big = $client->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q');

    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $ok->corrId, 'status' => 'answered', 'text' => 'x', 'data' => ['blocks' => [['start' => 'a']]]], 'd-1');
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $list->corrId, 'status' => 'answered', 'text' => 'x', 'data' => [1, 2]], 'd-2');
    agentMeshMsgFrame('agent.answer', AGENT_MESH_MSG_PEER, ['corr_id' => $big->corrId, 'status' => 'answered', 'text' => 'x', 'data' => ['b' => str_repeat('x', 70000)]], 'd-3');

    expect(AgentOutbound::find($ok->corrId)->result['data'])->toBe(['blocks' => [['start' => 'a']]])
        ->and(AgentOutbound::find($list->corrId)->status)->toBe('pending')
        ->and(AgentOutbound::find($big->corrId)->status)->toBe('pending');
    Event::assertDispatched(AgentResultReceived::class, fn ($e) => $e->corrId === $ok->corrId && $e->result['data'] === ['blocks' => [['start' => 'a']]]);
});

it('retries only the peers a previous announcement missed, at most every 10 minutes', function () {
    $other = str_repeat('e', 64);
    config(['p2p.daemon_base' => 'http://p2pd2.test']);
    $GLOBALS['agentMeshMsgDown'] = $other;
    Http::fake(['p2pd2.test/*' => function (Request $r) {
        if (str_contains($r->url(), '/identity')) {
            return Http::response(['endpoint_id' => AGENT_MESH_MSG_SELF]);
        }

        return $r['recipient'] === $GLOBALS['agentMeshMsgDown'] ? Http::response([], 500) : Http::response(['ok' => true]);
    }]);
    app(ProjectRoster::class)->receive(AGENT_MESH_MSG_PEER, [
        'project_ref' => agentMeshMsgProject()->toArray(), 'version' => 1, 'title' => 'P', 'repo_hint' => null,
        'members' => [['endpoint_id' => AGENT_MESH_MSG_SELF], ['endpoint_id' => AGENT_MESH_MSG_PEER], ['endpoint_id' => $other]],
    ]);
    app(AgentRegistry::class)->register(new AgentCard('code', 'Code', [new Capability('code.activity', 'read', true, 'x', [], fn () => [])]));
    $announcer = app(AgentCardAnnouncer::class);
    expect($announcer->announceAll())->toBe([$other]);

    $count = fn (string $to) => Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.card' && $r['recipient'] === $to)->count();
    $peerBefore = $count(AGENT_MESH_MSG_PEER);
    expect($announcer->announceIfChanged())->toBeFalse();

    $this->travel(11)->minutes();
    $GLOBALS['agentMeshMsgDown'] = null;
    expect($announcer->announceIfChanged())->toBeTrue()
        ->and($count(AGENT_MESH_MSG_PEER))->toBe($peerBefore)
        ->and($announcer->announceIfChanged())->toBeFalse();
});

it('lists what this node asked peers for the owner UI, newest first', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    $first = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), 'q1');
    $this->travel(1)->seconds();
    $second = app(AgentMeshClient::class)->requestAction(AGENT_MESH_MSG_PEER, 'tracker.plant', agentMeshMsgProject(), ['n' => 1]);

    $this->getJson('/api/agent-mesh/requests')->assertOk()
        ->assertJsonPath('items.0.corr_id', $second->corrId)->assertJsonPath('items.0.kind', 'action')
        ->assertJsonPath('items.1.corr_id', $first->corrId)->assertJsonPath('items.1.status', 'pending')
        ->assertJsonPath('items.1.peer', AGENT_MESH_MSG_PEER);
});

it('sends an action request under a caller-supplied corr_id and refuses a malformed or reused one', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    $client = app(AgentMeshClient::class);

    $sent = $client->requestAction(AGENT_MESH_MSG_PEER, 'tracker.plant', agentMeshMsgProject(), ['n' => 1], null, 'pkg-row-00000001');
    expect($sent->corrId)->toBe('pkg-row-00000001')->and(AgentOutbound::find('pkg-row-00000001'))->not->toBeNull();

    expect(fn () => $client->requestAction(AGENT_MESH_MSG_PEER, 'tracker.plant', agentMeshMsgProject(), [], null, 'pkg-row-00000001'))->toThrow(InvalidArgumentException::class)
        ->and(fn () => $client->requestAction(AGENT_MESH_MSG_PEER, 'tracker.plant', agentMeshMsgProject(), [], null, 'bad id!'))->toThrow(InvalidArgumentException::class)
        ->and(AgentOutbound::count())->toBe(1);
});

it('turns a corr_id taken between the check and the insert into InvalidArgumentException', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    AgentOutbound::creating(function (AgentOutbound $row) {
        DB::table('agent_outbound')->insert(['corr_id' => $row->corr_id, 'recipient' => $row->recipient, 'kind' => 'action', 'capability' => $row->capability,
            'project_key' => $row->project_key, 'project_ref' => json_encode($row->project_ref), 'status' => 'pending', 'created_at' => now(), 'updated_at' => now()]);
    });

    app(AgentMeshClient::class)->requestAction(AGENT_MESH_MSG_PEER, 'tracker.plant', agentMeshMsgProject(), [], null, 'pkg-race-0000001');
})->throws(InvalidArgumentException::class);

it('pages the outbound list with a before_id cursor and caps the page size', function () {
    agentMeshMsgShare();
    agentMeshMsgCard();
    $ids = [];
    foreach (range(1, 3) as $i) {
        $ids[] = app(AgentMeshClient::class)->ask(AGENT_MESH_MSG_PEER, 'tracker.member_activity', agentMeshMsgProject(), "q{$i}")->corrId;
        $this->travel(1)->seconds();
    }

    $first = $this->getJson('/api/agent-mesh/requests?limit=2')->assertOk()->json('items');
    expect(array_column($first, 'corr_id'))->toBe([$ids[2], $ids[1]]);
    $next = $this->getJson('/api/agent-mesh/requests?limit=2&before_id='.$ids[1])->json('items');
    expect(array_column($next, 'corr_id'))->toBe([$ids[0]]);
    $this->getJson('/api/agent-mesh/requests?limit=5000')->assertOk()->assertJsonCount(3, 'items');
});

it('rejects a cross-site request to the outbound list', function () {
    $this->withHeaders(['Sec-Fetch-Site' => 'cross-site'])->getJson('/api/agent-mesh/requests')->assertForbidden();
});

it('answers 422 for an unknown before_id cursor', function () {
    $this->getJson('/api/agent-mesh/requests?before_id=nope-nope-nope')->assertStatus(422);
});

it('lists the denied contacts for the audit log menu', function () {
    app(ContactOverrides::class)->deny(AGENT_MESH_MSG_PEER);

    $this->getJson('/api/agent-mesh/overrides')->assertOk()->assertJsonPath('denied', [AGENT_MESH_MSG_PEER]);
});
