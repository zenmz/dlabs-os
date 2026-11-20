<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Events\RosterChanged;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use App\Services\P2pService;
use Illuminate\Database\QueryException;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_ROSTER_SELF = 'a1000000000000000000000000000000000000000000000000000000000000a1';
const AGENT_MESH_ROSTER_CREATOR = 'c1000000000000000000000000000000000000000000000000000000000000c1';
const AGENT_MESH_ROSTER_MEMBER = 'b1000000000000000000000000000000000000000000000000000000000000b1';
const AGENT_MESH_ROSTER_OTHER = 'd1000000000000000000000000000000000000000000000000000000000000d1';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_ROSTER_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);
});

function agentMeshRosterProject(string $creator = AGENT_MESH_ROSTER_CREATOR, string $uid = 'proj-1', string $provider = 'tracker'): ProjectRef
{
    return new ProjectRef($provider, $uid, $creator);
}

function agentMeshRosterPayload(ProjectRef $project, int $version, array $memberIds, ?string $repo = 'git@example.test:team/app.git'): array
{
    return [
        'project_ref' => $project->toArray(),
        'version' => $version,
        'title' => 'App',
        'repo_hint' => $repo,
        'members' => array_map(fn ($id) => ['endpoint_id' => $id, 'display_name' => 'M'.substr($id, 0, 2)], $memberIds),
    ];
}

function agentMeshDeliverRoster(string $sender, mixed $payload, string $id = 'r-1'): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox',
        'app' => 'droster',
        'msg_type' => 'roster',
        'id' => $id,
        'sender' => $sender,
        'payload' => is_string($payload) ? $payload : json_encode($payload),
    ]));
}

it('answers membership on a node with no publishing package once a valid roster arrived', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]));

    $roster = app(ProjectRoster::class);
    expect($roster->isMember(AGENT_MESH_ROSTER_MEMBER, $project))->toBeTrue()
        ->and($roster->isMember(AGENT_MESH_ROSTER_CREATOR, $project))->toBeTrue()
        ->and($roster->isMember(AGENT_MESH_ROSTER_OTHER, $project))->toBeFalse();
});

it('drops a roster whose sender is not project_ref.creator, even when none is stored yet', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_OTHER, agentMeshRosterPayload($project, 5, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_OTHER]));

    expect(app(ProjectRoster::class)->find($project))->toBeNull()
        ->and(AgentAuditEntry::where('kind', 'roster')->where('summary', 'not_creator')->count())->toBe(1);
});

it('drops a roster whose version is not greater than the stored one', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 3, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]), 'r-3');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 3, [AGENT_MESH_ROSTER_SELF]), 'r-3b');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 2, [AGENT_MESH_ROSTER_SELF]), 'r-2');

    $roster = app(ProjectRoster::class);
    expect($roster->find($project)->version)->toBe(3)
        ->and($roster->isMember(AGENT_MESH_ROSTER_MEMBER, $project))->toBeTrue();
});

it('replaces the whole list so a removed member stops being a member without a reload', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]), 'r-1');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 2, [AGENT_MESH_ROSTER_SELF]), 'r-2');

    expect(app(ProjectRoster::class)->isMember(AGENT_MESH_ROSTER_MEMBER, $project))->toBeFalse();
});

it('lists members with display names', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER, AGENT_MESH_ROSTER_OTHER]));

    $members = app(ProjectRoster::class)->membersOf($project);
    expect(array_column($members, 'endpoint_id'))->toBe([AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER, AGENT_MESH_ROSTER_OTHER])
        ->and($members[1]['display_name'])->toBe('Mb1');
});

it('returns repo_hint from repoOf, and null without a roster', function () {
    $project = agentMeshRosterProject();
    $roster = app(ProjectRoster::class);
    expect($roster->repoOf($project))->toBeNull();

    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF]));
    expect($roster->repoOf($project))->toBe('git@example.test:team/app.git');
});

it('ignores membership claims that are not in the core roster', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF]), 'r-1');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_OTHER, agentMeshRosterPayload($project, 2, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_OTHER]), 'r-2');

    expect(app(ProjectRoster::class)->isMember(AGENT_MESH_ROSTER_OTHER, $project))->toBeFalse();
});

it('answers false and empty without any roster', function () {
    $roster = app(ProjectRoster::class);
    expect($roster->isMember(AGENT_MESH_ROSTER_MEMBER, agentMeshRosterProject()))->toBeFalse()
        ->and($roster->sharedProjects(AGENT_MESH_ROSTER_MEMBER))->toBe([]);
});

it('sends a new version to removed endpoints too, so they learn they are out', function () {
    $project = new ProjectRef('tracker', 'own-1', AGENT_MESH_ROSTER_SELF);
    $roster = app(ProjectRoster::class);
    $roster->publish($project, 'Own', null, [['endpoint_id' => AGENT_MESH_ROSTER_MEMBER], ['endpoint_id' => AGENT_MESH_ROSTER_OTHER]]);
    $result = $roster->publish($project, 'Own', null, [['endpoint_id' => AGENT_MESH_ROSTER_MEMBER]]);

    expect($result['version'])->toBe(2)
        ->and($result['sent'])->toEqualCanonicalizing([AGENT_MESH_ROSTER_MEMBER, AGENT_MESH_ROSTER_OTHER]);
    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send')
        && $r['recipient'] === AGENT_MESH_ROSTER_OTHER && $r['app'] === 'droster' && $r['id'] === 'roster:'.$project->key().':2');
});

it('makes a removed node drop the project from its shared projects', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]), 'r-1');
    $roster = app(ProjectRoster::class);
    expect($roster->sharedProjects(AGENT_MESH_ROSTER_MEMBER))->toHaveCount(1);

    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 2, [AGENT_MESH_ROSTER_MEMBER]), 'r-2');
    expect($roster->isMember(AGENT_MESH_ROSTER_SELF, $project))->toBeFalse()
        ->and($roster->sharedProjects(AGENT_MESH_ROSTER_MEMBER))->toBe([]);
});

it('keeps two projects linked to one repo as separate rosters', function () {
    $a = agentMeshRosterProject(uid: 'a', provider: 'tracker');
    $b = agentMeshRosterProject(uid: 'b', provider: 'spec');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($a, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]), 'r-a');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($b, 1, [AGENT_MESH_ROSTER_SELF]), 'r-b');

    $roster = app(ProjectRoster::class);
    expect($roster->isMember(AGENT_MESH_ROSTER_MEMBER, $a))->toBeTrue()
        ->and($roster->isMember(AGENT_MESH_ROSTER_MEMBER, $b))->toBeFalse();
});

it('stores two projects with the same provider and uid but different creators separately', function () {
    $a = agentMeshRosterProject(creator: AGENT_MESH_ROSTER_CREATOR);
    $b = agentMeshRosterProject(creator: AGENT_MESH_ROSTER_OTHER);
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($a, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]), 'r-a');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_OTHER, agentMeshRosterPayload($b, 1, [AGENT_MESH_ROSTER_SELF]), 'r-b');

    $roster = app(ProjectRoster::class);
    expect($roster->find($a))->not->toBeNull()
        ->and($roster->find($b))->not->toBeNull()
        ->and($roster->isMember(AGENT_MESH_ROSTER_MEMBER, $b))->toBeFalse();
});

it('refuses to publish a roster for a project this node did not create', function () {
    app(ProjectRoster::class)->publish(agentMeshRosterProject(), 'X', null, []);
})->throws(InvalidArgumentException::class);

it('drops and logs a malformed roster once per message', function () {
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, '{not json', 'bad-1');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, '{not json', 'bad-1');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload(agentMeshRosterProject(), 1, ['not-an-endpoint']), 'bad-2');

    expect(AgentAuditEntry::where('summary', 'malformed')->count())->toBe(2);
});

it('announces added and removed members through RosterChanged', function () {
    Event::fake([RosterChanged::class]);
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]), 'r-1');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 2, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_OTHER]), 'r-2');

    Event::assertDispatched(RosterChanged::class, fn (RosterChanged $e) => $e->added === [AGENT_MESH_ROSTER_OTHER] && $e->removed === [AGENT_MESH_ROSTER_MEMBER]);
});

it('drops a roster with a non-string project_ref field without throwing', function () {
    $payload = agentMeshRosterPayload(agentMeshRosterProject(), 1, [AGENT_MESH_ROSTER_SELF]);
    $payload['project_ref']['provider'] = ['x'];
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, $payload, 'arr-1');

    expect(AgentAuditEntry::where('summary', 'malformed')->count())->toBe(1);
});

it('drops a roster with a non-string display_name, title, or repo_hint without throwing', function () {
    $project = agentMeshRosterProject();
    $a = agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF]);
    $a['members'][0]['display_name'] = ['x'];
    $b = agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF]);
    $b['title'] = ['x'];
    $c = agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF], repo: null);
    $c['repo_hint'] = 42;
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, $a, 'arr-a');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, $b, 'arr-b');
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, $c, 'arr-c');

    expect(app(ProjectRoster::class)->find($project))->toBeNull()
        ->and(AgentAuditEntry::where('summary', 'malformed')->count())->toBe(3);
});

it('logs a frame without id with a null message id', function () {
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'droster', 'msg_type' => 'roster',
        'sender' => AGENT_MESH_ROSTER_OTHER, 'payload' => '[]',
    ]));

    expect(AgentAuditEntry::first()->message_id)->toBeNull();
});

it('rejects control characters in provider or uid', function () {
    new ProjectRef("tracker\0x", 'uid', AGENT_MESH_ROSTER_CREATOR);
})->throws(InvalidArgumentException::class);

it('fails closed on shared projects when this node has no identity', function () {
    $project = agentMeshRosterProject();
    agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload($project, 1, [AGENT_MESH_ROSTER_SELF, AGENT_MESH_ROSTER_MEMBER]));
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    config(['p2p.daemon_base' => 'http://p2pd-down.test']);
    Http::fake(['p2pd-down.test/*' => Http::response([], 500)]);

    expect(app(ProjectRoster::class)->sharedProjects(AGENT_MESH_ROSTER_MEMBER))->toBe([]);
});

it('cuts title and repo_hint to the receiver limits before sending', function () {
    $project = new ProjectRef('tracker', 'own-2', AGENT_MESH_ROSTER_SELF);
    app(ProjectRoster::class)->publish($project, str_repeat('t', 300), str_repeat('r', 600), [['endpoint_id' => AGENT_MESH_ROSTER_MEMBER]]);

    Http::assertSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'roster'
        && mb_strlen(json_decode($r['payload'], true)['title']) === ProjectRoster::TITLE_MAX
        && mb_strlen(json_decode($r['payload'], true)['repo_hint']) === ProjectRoster::REPO_HINT_MAX);
});

it('lets a database error escape so the frame is replayed, not dropped as malformed', function () {
    $roster = Mockery::mock(ProjectRoster::class);
    $roster->shouldReceive('receive')->andThrow(new QueryException('sqlite', 'insert', [], new PDOException('database is locked')));
    app()->instance(ProjectRoster::class, $roster);

    expect(fn () => agentMeshDeliverRoster(AGENT_MESH_ROSTER_CREATOR, agentMeshRosterPayload(agentMeshRosterProject(), 1, [AGENT_MESH_ROSTER_SELF])))
        ->toThrow(QueryException::class)
        ->and(AgentAuditEntry::count())->toBe(0);
});
