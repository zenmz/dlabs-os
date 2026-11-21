<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\FocusState;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Contracts\LocalRepoResolver;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Inbound\ResultFields;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Policy\AnswerFailed;
use App\AgentMesh\Policy\ApprovalTokens;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\GitRemoteRepoResolver;
use App\AgentMesh\Policy\PolicyGates;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\Policy\RepoBindings;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use App\Models\Project;
use App\Services\P2pService;
use Illuminate\Http\Client\Request;
use Illuminate\Http\Client\RequestException;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_POL_SELF = 'a3000000000000000000000000000000000000000000000000000000000000a3';
const AGENT_MESH_POL_MEMBER = 'b3000000000000000000000000000000000000000000000000000000000000b3';
const AGENT_MESH_POL_CONTACT = 'c3000000000000000000000000000000000000000000000000000000000000c3';
const AGENT_MESH_POL_STRANGER = 'd3000000000000000000000000000000000000000000000000000000000000d3';
const AGENT_MESH_POL_REPO = 'git@example.test:team/app.git';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    app()->offsetUnset(IsolatedAnswerer::class);
    app()->offsetUnset(ContactBudget::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_POL_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        'p2pd.test/crdt/contacts*' => Http::response(['contacts' => [
            ['endpoint_id' => AGENT_MESH_POL_MEMBER], ['endpoint_id' => AGENT_MESH_POL_CONTACT],
        ]]),
    ]);

    app(ProjectRoster::class)->receive(AGENT_MESH_POL_SELF, [
        'project_ref' => agentMeshPolProject()->toArray(), 'version' => 1, 'title' => 'App', 'repo_hint' => AGENT_MESH_POL_REPO,
        'members' => [['endpoint_id' => AGENT_MESH_POL_SELF], ['endpoint_id' => AGENT_MESH_POL_MEMBER]],
    ]);

    $GLOBALS['agentMeshPolRuns'] = [];
    $record = function (string $id) {
        return function ($call) use ($id) {
            $GLOBALS['agentMeshPolRuns'][] = [$id, $call->args];

            return ['text' => "ran {$id}", 'tools' => ['scoped.read'], 'cost' => 0.01];
        };
    };
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.member_activity', 'read', false, 'x', [], $record('tracker.member_activity')),
        new Capability('tracker.summary', 'read', true, 'x', [], $record('tracker.summary')),
        new Capability('tracker.plant', 'action', false, 'x', [], $record('tracker.plant')),
    ]));
    app(AgentRegistry::class)->register(new AgentCard('code', 'Code', [
        new Capability('code.activity', 'read', false, 'x', [], $record('code.activity')),
        new Capability('code.audit_repo', 'action', false, 'x', [], $record('code.audit_repo')),
    ]));
    app(PolicyGates::class)->readsRepo('code.activity');
    app(PolicyGates::class)->readsRepo('code.audit_repo');
});

function agentMeshPolProject(): ProjectRef
{
    return new ProjectRef('tracker', 'p-1', AGENT_MESH_POL_SELF);
}

function agentMeshPolSend(string $sender, string $type, array $payload, ?string $id = null): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dagent', 'msg_type' => $type, 'sender' => $sender,
        'id' => $id ?? 'm-'.bin2hex(random_bytes(4)), 'payload' => json_encode($payload),
    ]));
}

function agentMeshPolAsk(string $sender, string $capability, string $corr = 'corr-ask-1', array $args = []): void
{
    agentMeshPolSend($sender, 'agent.ask', [
        'corr_id' => $corr, 'capability' => $capability, 'project_ref' => agentMeshPolProject()->toArray(),
        'question' => 'What is going on?', 'args' => (object) $args,
    ]);
}

function agentMeshPolAction(string $sender, string $capability, string $corr = 'corr-act-1', array $args = ['n' => 1]): void
{
    agentMeshPolSend($sender, 'agent.action_request', [
        'corr_id' => $corr, 'capability' => $capability, 'project_ref' => agentMeshPolProject()->toArray(), 'args' => $args,
    ]);
}

function agentMeshPolReplied(string $to, string $type, string $status, ?string $reason = null): bool
{
    return Http::recorded(function (Request $r) use ($to, $type, $status, $reason) {
        if (! str_contains($r->url(), '/mailbox/send') || $r['recipient'] !== $to || $r['type'] !== $type) {
            return false;
        }
        $p = json_decode($r['payload'], true);

        return $p['status'] === $status && ($p['reason'] ?? null) === $reason;
    })->isNotEmpty();
}

function agentMeshPolRan(string $id): int
{
    return count(array_filter($GLOBALS['agentMeshPolRuns'], fn ($run) => $run[0] === $id));
}

it('answers a member read automatically', function () {
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity');

    expect(agentMeshPolRan('tracker.member_activity'))->toBe(1)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'answered'))->toBeTrue();
    $entry = AgentAuditEntry::where('corr_id', 'corr-ask-1')->first();
    expect($entry->decision)->toBe('allowed')->and($entry->tools)->toBe(['scoped.read'])->and($entry->cost)->toBe(0.01);
});

it('queues a member action for approval without running it', function () {
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');

    expect(agentMeshPolRan('tracker.plant'))->toBe(0)
        ->and(AgentInbound::where('corr_id', 'corr-act-1')->value('state'))->toBe('pending_approval')
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'pending_approval'))->toBeTrue();
});

it('refuses a known contact outside the roster with not_member', function () {
    agentMeshPolAsk(AGENT_MESH_POL_CONTACT, 'tracker.member_activity');
    agentMeshPolAction(AGENT_MESH_POL_CONTACT, 'tracker.plant');

    expect(agentMeshPolRan('tracker.member_activity') + agentMeshPolRan('tracker.plant'))->toBe(0)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_CONTACT, 'agent.answer', 'denied', 'not_member'))->toBeTrue()
        ->and(agentMeshPolReplied(AGENT_MESH_POL_CONTACT, 'agent.action_result', 'rejected', 'not_member'))->toBeTrue();
});

it('blocks everything for a denied member with reason blocked', function () {
    app(ContactOverrides::class)->deny(AGENT_MESH_POL_MEMBER);
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity');
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'blocked'))->toBeTrue()
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'rejected', 'blocked'))->toBeTrue()
        ->and(AgentInbound::count())->toBe(0);
});

it('drops an unknown sender without reply but audits it as denied', function () {
    agentMeshPolAsk(AGENT_MESH_POL_STRANGER, 'tracker.member_activity');

    Http::assertNotSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['recipient'] === AGENT_MESH_POL_STRANGER);
    expect(AgentAuditEntry::where('sender', AGENT_MESH_POL_STRANGER)->where('decision', 'denied')->count())->toBe(1)
        ->and(AgentInbound::count())->toBe(0);
});

it('caps audit rows for repeated stranger traffic', function () {
    foreach (range(1, 40) as $i) {
        agentMeshPolAsk(AGENT_MESH_POL_STRANGER, 'tracker.member_activity', 'corr-spam-'.$i);
    }

    expect(AgentAuditEntry::where('sender', AGENT_MESH_POL_STRANGER)->count())->toBe(30);
});

it('drops a malformed request without throwing or replying', function () {
    agentMeshPolSend(AGENT_MESH_POL_MEMBER, 'agent.ask', ['corr_id' => ['x'], 'capability' => 1, 'project_ref' => 'no']);

    expect(AgentInbound::count())->toBe(0)
        ->and(AgentAuditEntry::where('summary', 'malformed')->count())->toBe(1);
    Http::assertNotSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] !== 'agent.card');
});

it('queues the same action only once and resends the stored reply', function () {
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');

    expect(AgentInbound::where('corr_id', 'corr-act-1')->count())->toBe(1);
});

it('rejects with owner_rejected and never runs the action', function () {
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');
    app(ApprovalQueue::class)->reject(AGENT_MESH_POL_MEMBER, 'corr-act-1');

    expect(agentMeshPolRan('tracker.plant'))->toBe(0)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'rejected', 'owner_rejected'))->toBeTrue()
        ->and(AgentAuditEntry::where('corr_id', 'corr-act-1')->first()->owner_decision)->toBe('rejected');
});

it('runs an approved action once, even when approved twice', function () {
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');
    $queue = app(ApprovalQueue::class);

    expect($queue->approve(AGENT_MESH_POL_MEMBER, 'corr-act-1'))->toBe(['status' => 'done'])
        ->and($queue->approve(AGENT_MESH_POL_MEMBER, 'corr-act-1'))->toBe(['status' => 'not_pending'])
        ->and(agentMeshPolRan('tracker.plant'))->toBe(1)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'done'))->toBeTrue();
    $entry = AgentAuditEntry::where('corr_id', 'corr-act-1')->first();
    expect($entry->decision)->toBe('queued')->and($entry->owner_decision)->toBe('approved')->and($entry->result)->toBe('done');
});

it('re-checks membership at approval', function () {
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');
    app(ProjectRoster::class)->receive(AGENT_MESH_POL_SELF, [
        'project_ref' => agentMeshPolProject()->toArray(), 'version' => 2, 'title' => 'App', 'repo_hint' => null,
        'members' => [['endpoint_id' => AGENT_MESH_POL_SELF]],
    ]);

    expect(app(ApprovalQueue::class)->approve(AGENT_MESH_POL_MEMBER, 'corr-act-1'))->toBe(['status' => 'rejected', 'reason' => 'not_member'])
        ->and(agentMeshPolRan('tracker.plant'))->toBe(0);
});

it('binds the approval token to sender, corr_id, capability, and args, and allows one use within 24 hours', function () {
    $tokens = app(ApprovalTokens::class);
    $hash = InboundRequests::argsHash(['n' => 1]);
    $token = $tokens->issue(AGENT_MESH_POL_MEMBER, 'corr-x', 'tracker.plant', $hash);

    expect($tokens->consume($token, AGENT_MESH_POL_MEMBER, 'corr-x', 'tracker.plant', InboundRequests::argsHash(['n' => 2])))->toBeFalse()
        ->and($tokens->consume($token, AGENT_MESH_POL_MEMBER, 'corr-x', 'tracker.summary', $hash))->toBeFalse()
        ->and($tokens->consume($token, AGENT_MESH_POL_MEMBER, 'corr-x', 'tracker.plant', $hash))->toBeTrue()
        ->and($tokens->consume($token, AGENT_MESH_POL_MEMBER, 'corr-x', 'tracker.plant', $hash))->toBeFalse();

    $late = $tokens->issue(AGENT_MESH_POL_MEMBER, 'corr-y', 'tracker.plant', $hash);
    $this->travel(25)->hours();
    expect($tokens->consume($late, AGENT_MESH_POL_MEMBER, 'corr-y', 'tracker.plant', $hash))->toBeFalse();
});

it('expires an undecided action after 7 days and one whose sender left the roster', function () {
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');
    $this->travel(8)->days();

    expect(app(ApprovalQueue::class)->expire())->toBe(1)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'rejected', 'expired'))->toBeTrue();
});

it('lets a package gate tighten but never loosen', function () {
    app(PolicyGates::class)->gate('tracker.member_activity', fn () => false);
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity');
    app(PolicyGates::class)->gate('tracker.summary', fn () => true);
    agentMeshPolAsk(AGENT_MESH_POL_CONTACT, 'tracker.summary', 'corr-ask-2');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'package_gate'))->toBeTrue()
        ->and(agentMeshPolReplied(AGENT_MESH_POL_CONTACT, 'agent.answer', 'denied', 'not_member'))->toBeTrue()
        ->and(agentMeshPolRan('tracker.member_activity') + agentMeshPolRan('tracker.summary'))->toBe(0);
});

function agentMeshPolRepoDir(): string
{
    $dir = sys_get_temp_dir().DIRECTORY_SEPARATOR.'agentmesh-bind-'.uniqid();
    mkdir($dir, 0700, true);

    return realpath($dir);
}

it('answers repo_unlinked for a repo-scoped read until the owner confirms the binding', function () {
    app()->instance(LocalRepoResolver::class, new class implements LocalRepoResolver
    {
        public function localPathFor(string $remote): ?string
        {
            return '/suggested/clone';
        }
    });
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'code.activity');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'repo_unlinked'))->toBeTrue()
        ->and(app(RepoBindings::class)->suggest(agentMeshPolProject()))->toBe('/suggested/clone');
});

it('makes a confirmed read ignore the caller repo and use the bound path', function () {
    $dir = agentMeshPolRepoDir();
    app(RepoBindings::class)->confirm(agentMeshPolProject(), $dir);
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'code.activity', args: ['repo' => 'git@evil.test:x/y.git', '_repo_path' => '/etc']);

    $run = collect($GLOBALS['agentMeshPolRuns'])->firstWhere(0, 'code.activity');
    expect($run[1]['_repo_path'])->toBe($dir)
        ->and($run[1])->not->toHaveKey('repo');
    rmdir($dir);
});

it('unlinks again when the roster repo_hint changes after confirmation', function () {
    $dir = agentMeshPolRepoDir();
    app(RepoBindings::class)->confirm(agentMeshPolProject(), $dir);
    app(ProjectRoster::class)->receive(AGENT_MESH_POL_SELF, [
        'project_ref' => agentMeshPolProject()->toArray(), 'version' => 2, 'title' => 'App', 'repo_hint' => 'git@other.test:x/z.git',
        'members' => [['endpoint_id' => AGENT_MESH_POL_SELF], ['endpoint_id' => AGENT_MESH_POL_MEMBER]],
    ]);
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'code.activity');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'repo_unlinked'))->toBeTrue();
    rmdir($dir);
});

it('rejects an action naming another repo, or a non-string repo, with repo_mismatch', function () {
    $dir = agentMeshPolRepoDir();
    app(RepoBindings::class)->confirm(agentMeshPolProject(), $dir);
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'code.audit_repo', 'corr-act-1', ['repo' => 'git@evil.test:x/y.git']);
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'code.audit_repo', 'corr-act-2', ['repo' => ['x']]);

    expect(AgentInbound::where('reason', 'repo_mismatch')->count())->toBe(2);
    rmdir($dir);
});

it('lists, confirms, and unbinds repo bindings through the owner API', function () {
    $dir = agentMeshPolRepoDir();
    $ref = agentMeshPolProject()->toArray();
    $this->putJson('/api/agent-mesh/repo-bindings', ['project_ref' => $ref, 'path' => $dir])->assertOk()->assertJson(['bound' => $dir]);
    $this->getJson('/api/agent-mesh/repo-bindings')->assertOk()->assertJsonPath('items.0.bound', $dir);
    $this->putJson('/api/agent-mesh/repo-bindings', ['project_ref' => $ref, 'path' => '/no/such/dir'])->assertStatus(422);
    $this->deleteJson('/api/agent-mesh/repo-bindings', ['project_ref' => $ref])->assertOk();
    expect(app(RepoBindings::class)->bound(agentMeshPolProject()))->toBeNull();
    rmdir($dir);
});

it('answers unavailable for a capability this node does not have', function () {
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'absent.capability');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'unavailable'))->toBeTrue();
});

it('refuses with rate after 6 requests per minute across sessions', function () {
    foreach (range(1, 7) as $i) {
        agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity', 'corr-rate-'.$i);
    }

    expect(agentMeshPolRan('tracker.member_activity'))->toBe(6)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'rate'))->toBeTrue();
});

it('refuses the 21st action of the day with rate', function () {
    foreach (range(1, 21) as $i) {
        agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant', 'corr-day-'.$i);
        $this->travel(61)->seconds();
    }

    expect(AgentInbound::where('state', 'pending_approval')->count())->toBe(20)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'rejected', 'rate'))->toBeTrue();
});

it('denies a model read with budget when the contact budget is exhausted, but still answers model-free reads', function () {
    app()->instance(ContactBudget::class, new class implements ContactBudget
    {
        public function exhausted(): bool
        {
            return true;
        }
    });
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary');
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity', 'corr-ask-2');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'budget'))->toBeTrue()
        ->and(agentMeshPolRan('tracker.member_activity'))->toBe(1);
});

it('keeps a model read queued until an answerer is bound, then answers it', function () {
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary');
    expect(AgentInbound::where('corr_id', 'corr-ask-1')->value('state'))->toBe('queued_model')
        ->and(agentMeshPolRan('tracker.summary'))->toBe(0);

    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    expect(app(InboundRequests::class)->retryQueued())->toBe(1)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'answered'))->toBeTrue();
});

it('keeps a model read queued while the answerer daemon is down, however often it is retried', function () {
    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.summary', 'read', true, 'x', [], fn () => throw new AnswererUnavailable),
    ]));
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary');
    foreach (range(1, 5) as $ignored) {
        app(InboundRequests::class)->retryQueued();
    }

    expect(AgentInbound::where('corr_id', 'corr-ask-1')->value('state'))->toBe('queued_model');
    Http::assertNotSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.answer');
});

it('propagates AnswererUnavailable out of invoke instead of turning it into failed', function () {
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.summary', 'read', true, 'x', [], fn () => throw new AnswererUnavailable),
    ]));

    app(AgentRegistry::class)->invoke('tracker.summary', [], Caller::owner());
})->throws(AnswererUnavailable::class);

it('keeps an approved action waiting while its model daemon is down, then finishes it', function () {
    $GLOBALS['agentMeshPolDown'] = true;
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.plant', 'action', true, 'x', [], function () {
            if ($GLOBALS['agentMeshPolDown']) {
                throw new AnswererUnavailable;
            }

            return 'planted';
        }),
    ]));
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');

    expect(app(ApprovalQueue::class)->approve(AGENT_MESH_POL_MEMBER, 'corr-act-1'))->toBe(['status' => 'approved_waiting']);
    $GLOBALS['agentMeshPolDown'] = false;
    expect(app(ApprovalQueue::class)->retryApproved())->toBe(1)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'done'))->toBeTrue();
});

it('resolves a repo from the core projects table on a node without code roots', function () {
    $dir = sys_get_temp_dir().DIRECTORY_SEPARATOR.'agentmesh-repo-'.uniqid();
    mkdir($dir.DIRECTORY_SEPARATOR.'.git', 0700, true);
    file_put_contents($dir.DIRECTORY_SEPARATOR.'.git'.DIRECTORY_SEPARATOR.'config', "[remote \"origin\"]\n\turl = https://example.test/team/app\n");
    Project::create(['name' => 'App', 'slug' => 'app-'.uniqid(), 'path' => $dir]);

    expect(app(GitRemoteRepoResolver::class)->localPathFor(AGENT_MESH_POL_REPO))->toBe($dir);

    unlink($dir.DIRECTORY_SEPARATOR.'.git'.DIRECTORY_SEPARATOR.'config');
    rmdir($dir.DIRECTORY_SEPARATOR.'.git');
    rmdir($dir);
});

it('denies reads with private but keeps presence, and rejects actions with private', function () {
    app(PrivateProjects::class)->set(agentMeshPolProject(), true);
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity');
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'private'))->toBeTrue()
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'rejected', 'private'))->toBeTrue();
});

it('denies reads with focus but still queues actions', function () {
    app()->instance(FocusState::class, new class implements FocusState
    {
        public function inFocus(): bool
        {
            return true;
        }
    });
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity');
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'focus'))->toBeTrue()
        ->and(AgentInbound::where('corr_id', 'corr-act-1')->value('state'))->toBe('pending_approval');
});

it('exposes the queue, decisions, overrides, and the private switch to the owner API', function () {
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');

    $this->getJson('/api/agent-mesh/queue')->assertOk()->assertJsonPath('items.0.corr_id', 'corr-act-1');
    $this->postJson('/api/agent-mesh/queue/corr-act-1/reject', ['sender' => AGENT_MESH_POL_MEMBER])
        ->assertOk()->assertJson(['status' => 'rejected', 'reason' => 'owner_rejected']);
    $this->postJson('/api/agent-mesh/queue/corr-act-1/approve', ['sender' => AGENT_MESH_POL_MEMBER])->assertStatus(409);
    $this->putJson('/api/agent-mesh/overrides/'.AGENT_MESH_POL_MEMBER, ['deny' => true])->assertOk()->assertJson(['deny' => true]);
    $this->putJson('/api/agent-mesh/private', ['project_ref' => agentMeshPolProject()->toArray(), 'private' => true])
        ->assertOk()->assertJson(['private' => true]);
    $this->getJson('/api/agent-mesh/audit?decision=queued')->assertOk()->assertJsonCount(1, 'items');
    $this->putJson('/api/agent-mesh/overrides/not-an-id', ['deny' => true])->assertStatus(422)->assertJsonPath('key', 'agent_mesh.invalid_endpoint');
});

it('counts refusals against the per-minute limit before membership and stores no question or args for them', function () {
    foreach (range(1, 8) as $i) {
        agentMeshPolSend(AGENT_MESH_POL_CONTACT, 'agent.ask', [
            'corr_id' => 'corr-flood-'.$i, 'capability' => 'tracker.member_activity', 'project_ref' => agentMeshPolProject()->toArray(),
            'question' => str_repeat('spam ', 500), 'args' => ['big' => str_repeat('x', 1000)],
        ]);
    }

    expect(AgentInbound::where('reason', 'not_member')->count())->toBe(6)
        ->and(AgentInbound::where('reason', 'rate')->count())->toBe(0)
        ->and(AgentAuditEntry::where('reason', 'rate')->count())->toBe(2)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_CONTACT, 'agent.answer', 'denied', 'rate'))->toBeTrue()
        ->and(AgentInbound::whereNotNull('question')->count())->toBe(0)
        ->and(AgentInbound::all()->every(fn ($row) => $row->args === []))->toBeTrue()
        ->and(AgentAuditEntry::whereNotNull('input')->count())->toBe(0);
});

it('sends only real strings to a peer, never an encoded structure', function () {
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.member_activity', 'read', false, 'x', [], fn () => ['text' => ['secret' => 'x'], 'internal' => 'leak']),
    ]));
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity');

    $payload = json_decode(Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.answer')->first()[0]['payload'], true);
    expect($payload['text'])->toBe(ResultFields::NO_TEXT)
        ->and(json_encode($payload))->not->toContain('leak');
});

it('re-checks the private switch and the repo binding at approval', function () {
    $dir = agentMeshPolRepoDir();
    app(RepoBindings::class)->confirm(agentMeshPolProject(), $dir);
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant', 'corr-act-1');
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'code.audit_repo', 'corr-act-2', []);
    app(PrivateProjects::class)->set(agentMeshPolProject(), true);
    expect(app(ApprovalQueue::class)->approve(AGENT_MESH_POL_MEMBER, 'corr-act-1'))->toBe(['status' => 'rejected', 'reason' => 'private']);

    app(PrivateProjects::class)->set(agentMeshPolProject(), false);
    app(RepoBindings::class)->unbind(agentMeshPolProject());
    expect(app(ApprovalQueue::class)->approve(AGENT_MESH_POL_MEMBER, 'corr-act-2'))->toBe(['status' => 'rejected', 'reason' => 'repo_unlinked'])
        ->and(agentMeshPolRan('tracker.plant') + agentMeshPolRan('code.audit_repo'))->toBe(0);
    rmdir($dir);
});

it('checks the budget again when a queued model read is finally answered', function () {
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary');
    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    app()->instance(ContactBudget::class, new class implements ContactBudget
    {
        public function exhausted(): bool
        {
            return true;
        }
    });
    app(InboundRequests::class)->retryQueued();

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'budget'))->toBeTrue()
        ->and(agentMeshPolRan('tracker.summary'))->toBe(0);
});

it('replays the frame instead of treating the sender as a stranger when the contact list cannot be read', function () {
    config(['p2p.daemon_base' => 'http://p2pd-down.test']);
    Http::fake(['p2pd-down.test/*' => Http::response([], 500)]);

    expect(fn () => agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity'))->toThrow(RequestException::class)
        ->and(AgentAuditEntry::where('decision', 'denied')->count())->toBe(0);
});

it('answers focus-exempt reads that a package declared, and no others', function () {
    app()->instance(FocusState::class, new class implements FocusState
    {
        public function inFocus(): bool
        {
            return true;
        }
    });
    app(PolicyGates::class)->focusExempt('tracker.member_activity');
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity');
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'code.activity', 'corr-ask-2');

    expect(agentMeshPolRan('tracker.member_activity'))->toBe(1)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'focus'))->toBeTrue();
});

it('carries structured data only for model-free capabilities', function () {
    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.member_activity', 'read', false, 'x', [], fn () => ['text' => 'two tasks', 'data' => ['tasks' => [['id' => 1], ['id' => 2]]]]),
        new Capability('tracker.summary', 'read', true, 'x', [], fn () => ['text' => 'sum', 'data' => ['leak' => true]]),
        new Capability('tracker.listy', 'read', false, 'x', [], fn () => ['text' => 'list', 'data' => [1, 2, 3]]),
    ]));
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.member_activity', 'corr-data-1');
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary', 'corr-data-2');
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.listy', 'corr-data-3');

    $answers = Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'agent.answer')
        ->mapWithKeys(fn ($pair) => [json_decode($pair[0]['payload'], true)['corr_id'] => json_decode($pair[0]['payload'], true)]);
    expect($answers['corr-data-1']['data'])->toBe(['tasks' => [['id' => 1], ['id' => 2]]])
        ->and($answers['corr-data-2'])->not->toHaveKey('data')
        ->and($answers['corr-data-3'])->not->toHaveKey('data');
});

it('ends a model read whose answer budget ran out at once, without retrying', function () {
    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    $GLOBALS['agentMeshPolTries'] = 0;
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.summary', 'read', true, 'x', [], function () {
            $GLOBALS['agentMeshPolTries']++;
            throw new AnswerFailed('per-turn budget', null, 0.05);
        }),
    ]));
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary');
    app(InboundRequests::class)->retryQueued();

    expect($GLOBALS['agentMeshPolTries'])->toBe(1)
        ->and(AgentInbound::where('corr_id', 'corr-ask-1')->value('state'))->toBe('unavailable')
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'unavailable'))->toBeTrue();
});

it('answers denied with budget when the answerer refuses for the daily cap', function () {
    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.summary', 'read', true, 'x', [], fn () => throw new AnswerFailed('cap', RefusalReason::Budget)),
    ]));
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary');

    expect(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'denied', 'budget'))->toBeTrue();
});

it('retries a plain model failure only up to the failed-attempt limit', function () {
    app()->instance(IsolatedAnswerer::class, Mockery::mock(IsolatedAnswerer::class));
    $GLOBALS['agentMeshPolTries'] = 0;
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.summary', 'read', true, 'x', [], function () {
            $GLOBALS['agentMeshPolTries']++;
            throw new RuntimeException('HTTP 500');
        }),
    ]));
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary');
    foreach (range(1, 5) as $ignored) {
        app(InboundRequests::class)->retryQueued();
    }

    expect($GLOBALS['agentMeshPolTries'])->toBe(InboundRequests::FAILED_ATTEMPTS)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.answer', 'unavailable'))->toBeTrue();
});

it('ends a model read that waited too long or too often for the answerer as unavailable', function () {
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary', 'corr-old');
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary', 'corr-tried');
    agentMeshPolAsk(AGENT_MESH_POL_MEMBER, 'tracker.summary', 'corr-fresh');
    AgentInbound::where('corr_id', 'corr-old')->update(['waiting_since' => now()->subHours(InboundRequests::WAIT_HOURS + 1)]);
    AgentInbound::where('corr_id', 'corr-tried')->update(['attempts' => InboundRequests::WAIT_ATTEMPTS]);

    expect(app(InboundRequests::class)->expireWaiting())->toBe(2)
        ->and(AgentInbound::where('corr_id', 'corr-old')->value('state'))->toBe('unavailable')
        ->and(AgentInbound::where('corr_id', 'corr-tried')->value('state'))->toBe('unavailable')
        ->and(AgentInbound::where('corr_id', 'corr-fresh')->value('state'))->toBe('queued_model');
});

it('ends an approved action that waited too long for the answerer as unavailable', function () {
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.plant', 'action', true, 'x', [], fn () => throw new AnswererUnavailable),
    ]));
    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.plant');
    app(ApprovalQueue::class)->approve(AGENT_MESH_POL_MEMBER, 'corr-act-1');
    expect(app(ApprovalQueue::class)->expireWaiting())->toBe(0);

    $this->travel(InboundRequests::WAIT_HOURS + 1)->hours();
    expect(app(ApprovalQueue::class)->expireWaiting())->toBe(1)
        ->and(agentMeshPolReplied(AGENT_MESH_POL_MEMBER, 'agent.action_result', 'unavailable'))->toBeTrue();
});

it('answers unavailable to a member naming an owner-only capability and never runs it', function () {
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.member_activity', 'read', false, 'x', [], fn () => ['text' => 'x']),
        new Capability('tracker.create_task', 'action', false, 'x', [], function () {
            $GLOBALS['agentMeshPolRuns'][] = ['tracker.create_task', []];

            return ['summary' => 'made'];
        }, ownerOnly: true),
    ]));

    agentMeshPolAction(AGENT_MESH_POL_MEMBER, 'tracker.create_task', 'corr-owner-only');

    expect(agentMeshPolRan('tracker.create_task'))->toBe(0)
        ->and(AgentInbound::where('corr_id', 'corr-owner-only')->value('state'))->not->toBe('pending_approval')
        ->and(app(AgentRegistry::class)->cards()['tracker']->announced()['capabilities'])->toBe([['id' => 'tracker.member_activity', 'mode' => 'read', 'model' => false]]);
});
