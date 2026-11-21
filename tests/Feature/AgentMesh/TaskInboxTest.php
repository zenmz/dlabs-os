<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Events\TaskEventReceived;
use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\Models\AgentTaskInbox;
use App\AgentMesh\Models\AgentTaskOutbox;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Sweeper\AgentMeshSweeper;
use App\AgentMesh\Tasks\CoreTodoHandler;
use App\AgentMesh\Tasks\TaskHandlerFailed;
use App\AgentMesh\Tasks\TaskInbox;
use App\AgentMesh\Tasks\TaskKindHandler;
use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
use App\Services\P2pService;
use Illuminate\Http\Client\Request;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;

const AGENT_MESH_TSK_SELF = 'a7000000000000000000000000000000000000000000000000000000000000a7';
const AGENT_MESH_TSK_CREATOR = 'b7000000000000000000000000000000000000000000000000000000000000b7';
const AGENT_MESH_TSK_MEMBER = 'c7000000000000000000000000000000000000000000000000000000000000c7';
const AGENT_MESH_TSK_STRANGER = 'd7000000000000000000000000000000000000000000000000000000000000d7';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_TSK_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
        'p2pd.test/crdt/contacts*' => Http::response(['contacts' => [
            ['endpoint_id' => AGENT_MESH_TSK_CREATOR], ['endpoint_id' => AGENT_MESH_TSK_MEMBER], ['endpoint_id' => AGENT_MESH_TSK_STRANGER],
        ]]),
    ]);
    app(ProjectRoster::class)->receive(AGENT_MESH_TSK_CREATOR, [
        'project_ref' => agentMeshTskProject()->toArray(), 'version' => 1, 'title' => 'P', 'repo_hint' => 'git@example.test:t/app.git',
        'members' => [['endpoint_id' => AGENT_MESH_TSK_SELF], ['endpoint_id' => AGENT_MESH_TSK_MEMBER]],
    ]);
});

function agentMeshTskProject(): ProjectRef
{
    return new ProjectRef('tracker', 'p-1', AGENT_MESH_TSK_CREATOR);
}

function agentMeshTskSend(string $sender, string $type, array $payload): void
{
    event(new P2pInboundEvent([
        'type' => 'mailbox', 'app' => 'dtask', 'msg_type' => $type, 'sender' => $sender,
        'id' => 'm-'.bin2hex(random_bytes(6)), 'payload' => json_encode($payload),
    ]));
}

function agentMeshTskAssign(string $sender = AGENT_MESH_TSK_CREATOR, string $kind = 'general', string $ref = 'task-1', array $extra = []): void
{
    agentMeshTskSend($sender, 'task.assign', $extra + [
        'task_ref' => $ref, 'kind' => $kind, 'title' => 'Build login', 'description' => 'd', 'project_ref' => agentMeshTskProject()->toArray(),
        'repo_hint' => 'git@other.test:x/y.git', 'assigned_by' => $sender, 'assigned_by_name' => 'PM',
    ]);
}

function agentMeshTskSent(string $type, Closure $match): bool
{
    return Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === $type
        && $match(json_decode($r['payload'], true), $r['recipient']))->isNotEmpty();
}

function agentMeshTskHandler(): TaskKindHandler
{
    return new class implements TaskKindHandler
    {
        public array $calls = [];

        public function slug(): string
        {
            return 'code-pkg';
        }

        public function receive(AgentTaskInbox $task): string
        {
            $this->calls[] = ['receive', $task->task_ref];

            return 'local-'.$task->task_ref;
        }

        public function update(AgentTaskInbox $task, array $changes): void
        {
            $this->calls[] = ['update', $changes];
        }

        public function unassign(AgentTaskInbox $task, string $reason): void
        {
            $this->calls[] = ['unassign', $reason];
        }
    };
}

it('hands a task of a handled kind to its package, waiting for review, and acks with the package slug', function () {
    $handler = agentMeshTskHandler();
    app(TaskInbox::class)->registerHandler('code', $handler);
    agentMeshTskAssign(kind: 'code');

    $task = AgentTaskInbox::first();
    expect($task->state)->toBe('review')->and($task->local_ref)->toBe('local-task-1')
        ->and($handler->calls)->toBe([['receive', 'task-1']])
        ->and(agentMeshTskSent('task.ack', fn ($p, $to) => $to === AGENT_MESH_TSK_CREATOR && $p['accepted_by_app'] === 'code-pkg'))->toBeTrue();
});

it('lands a task of an unhandled kind as a core todo card and acks as core', function () {
    agentMeshTskAssign();

    $card = WorkspaceTask::first();
    expect($card->metadata['p2p_task_ref'])->toBe('task-1')->and($card->status)->toBe('todo')
        ->and(agentMeshTskSent('task.ack', fn ($p) => $p['accepted_by_app'] === 'core'))->toBeTrue();
});

it('answers owner_rejected when the owner rejects during review', function () {
    agentMeshTskAssign();
    $this->postJson('/api/agent-mesh/tasks/'.AgentTaskInbox::first()->id.'/reject')->assertOk();

    expect(agentMeshTskSent('task.reject', fn ($p) => $p['reason'] === 'owner_rejected'))->toBeTrue();
});

it('is idempotent on (task_ref, sender)', function () {
    agentMeshTskAssign();
    agentMeshTskAssign(extra: ['title' => 'Changed']);

    expect(AgentTaskInbox::count())->toBe(1)->and(AgentTaskInbox::first()->title)->toBe('Build login')
        ->and(WorkspaceTask::count())->toBe(1);
});

it('rejects a sender outside the roster with not_member, and a denied one with blocked', function () {
    agentMeshTskAssign(sender: AGENT_MESH_TSK_STRANGER);
    app(ContactOverrides::class)->deny(AGENT_MESH_TSK_MEMBER);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER, ref: 'task-2');

    expect(AgentTaskInbox::count())->toBe(0)
        ->and(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_STRANGER && $p['reason'] === 'not_member'))->toBeTrue()
        ->and(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_MEMBER && $p['reason'] === 'blocked'))->toBeTrue();
});

it('never rejects for a repo_hint that differs from repoOf', function () {
    agentMeshTskAssign(extra: ['repo_hint' => 'git@unrelated.test:a/b.git']);

    expect(AgentTaskInbox::count())->toBe(1)
        ->and(agentMeshTskSent('task.reject', fn () => true))->toBeFalse();
});

it('drops an assign whose assigned_by differs from the sender, without a reply', function () {
    agentMeshTskAssign(extra: ['assigned_by' => AGENT_MESH_TSK_MEMBER]);

    expect(AgentTaskInbox::count())->toBe(0)
        ->and(AgentAuditEntry::where('summary', 'malformed')->count())->toBe(1);
    Http::assertNotSent(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] !== 'agent.card');
});

it('lands tasks while the project is private or the owner is in focus', function () {
    app(PrivateProjects::class)->set(agentMeshTskProject(), true);
    agentMeshTskAssign();

    expect(AgentTaskInbox::first()->state)->toBe('review');
});

it('hands over immediately from project_ref.creator and sends task.released to the previous assigner', function () {
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_CREATOR);

    $task = AgentTaskInbox::first();
    expect($task->assigner)->toBe(AGENT_MESH_TSK_CREATOR)
        ->and(agentMeshTskSent('task.released', fn ($p, $to) => $to === AGENT_MESH_TSK_MEMBER && $p['new_assigner'] === AGENT_MESH_TSK_CREATOR))->toBeTrue()
        ->and(agentMeshTskSent('task.ack', fn ($p, $to) => $to === AGENT_MESH_TSK_CREATOR))->toBeTrue();
});

it('waits for the owner on a handover from a non-creator member, refuses it when declined, and expires it after 7 days', function () {
    app(ProjectRoster::class)->receive(AGENT_MESH_TSK_CREATOR, [
        'project_ref' => agentMeshTskProject()->toArray(), 'version' => 2, 'title' => 'P', 'repo_hint' => null,
        'members' => [['endpoint_id' => AGENT_MESH_TSK_SELF], ['endpoint_id' => AGENT_MESH_TSK_MEMBER], ['endpoint_id' => AGENT_MESH_TSK_STRANGER]],
    ]);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_CREATOR);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER);
    $task = AgentTaskInbox::first();
    expect($task->assigner)->toBe(AGENT_MESH_TSK_CREATOR)->and($task->pending_handover['sender'])->toBe(AGENT_MESH_TSK_MEMBER);

    $this->postJson("/api/agent-mesh/tasks/{$task->id}/handover", ['confirm' => false])->assertOk();
    expect(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_MEMBER && $p['reason'] === 'handover_refused'))->toBeTrue();

    agentMeshTskAssign(sender: AGENT_MESH_TSK_STRANGER);
    $this->travel(8)->days();
    app(AgentMeshSweeper::class)->tick();
    expect(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_STRANGER && $p['reason'] === 'expired'))->toBeTrue()
        ->and(AgentTaskInbox::first()->assigner)->toBe(AGENT_MESH_TSK_CREATOR);
});

it('applies a confirmed handover with a fresh seq for the new assigner', function () {
    agentMeshTskAssign(sender: AGENT_MESH_TSK_CREATOR);
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.update', ['task_ref' => 'task-1', 'seq' => 5, 'title' => 'v5']);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER);
    $this->postJson('/api/agent-mesh/tasks/'.AgentTaskInbox::first()->id.'/handover', ['confirm' => true])->assertOk();

    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.update', ['task_ref' => 'task-1', 'seq' => 1, 'title' => 'by member']);
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.update', ['task_ref' => 'task-1', 'seq' => 6, 'title' => 'old assigner']);

    expect(AgentTaskInbox::first()->title)->toBe('by member');
});

it('drops update or unassign that is not newer, or not from the assigner of record', function () {
    agentMeshTskAssign();
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.update', ['task_ref' => 'task-1', 'seq' => 5, 'title' => 'five']);
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.update', ['task_ref' => 'task-1', 'seq' => 4, 'title' => 'four']);
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.update', ['task_ref' => 'task-1', 'seq' => 5, 'title' => 'five again']);
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.unassign', ['task_ref' => 'task-1', 'seq' => 9, 'reason' => 'x']);

    expect(AgentTaskInbox::first()->title)->toBe('five')->and(AgentTaskInbox::first()->state)->toBe('review')
        ->and(WorkspaceTask::first()->title)->toBe('five');
});

it('stops sending status after unassign and reopens on a new assign from the assigner of record', function () {
    agentMeshTskAssign();
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.unassign', ['task_ref' => 'task-1', 'seq' => 1, 'reason' => 'moved']);
    WorkspaceTask::first()->update(['status' => 'in_progress']);
    expect(agentMeshTskSent('task.status', fn () => true))->toBeFalse()
        ->and(AgentTaskInbox::first()->state)->toBe('unassigned');

    agentMeshTskAssign();
    expect(AgentTaskInbox::first()->state)->toBe('review');
    WorkspaceTask::first()->update(['status' => 'done']);
    expect(agentMeshTskSent('task.status', fn ($p) => $p['status'] === 'done'))->toBeTrue();
});

it('sends task.status with a rising seq when the core card changes', function () {
    agentMeshTskAssign();
    $card = WorkspaceTask::first();
    $card->update(['status' => 'in_progress']);
    $card->update(['status' => 'done']);

    $seqs = Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'task.status')
        ->map(fn ($pair) => json_decode($pair[0]['payload'], true)['seq'])->values()->all();
    expect($seqs)->toBe([1, 2, 3]);
});

it('records assignee events on the assigner side and drops stale or unexpected ones', function () {
    Event::fake([TaskEventReceived::class]);
    $inbox = app(TaskInbox::class);
    $inbox->assign(AGENT_MESH_TSK_MEMBER, agentMeshTskProject(), 'task-9', 'code', 'Do it');
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.ack', ['task_ref' => 'task-9', 'accepted_by_app' => 'code-pkg']);
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.status', ['task_ref' => 'task-9', 'seq' => 2, 'status' => 'in_progress']);
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.status', ['task_ref' => 'task-9', 'seq' => 1, 'status' => 'todo']);
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.status', ['task_ref' => 'task-9', 'seq' => 3, 'status' => 'archived']);
    agentMeshTskSend(AGENT_MESH_TSK_STRANGER, 'task.status', ['task_ref' => 'task-9', 'seq' => 4, 'status' => 'done']);

    $row = AgentTaskOutbox::first();
    expect($row->accepted_by_app)->toBe('code-pkg')->and($row->status)->toBe('in_progress')->and($row->seq_in)->toBe(2);
    Event::assertDispatchedTimes(TaskEventReceived::class, 2);

    $inbox->unassign(AGENT_MESH_TSK_MEMBER, 'task-9', 'moved');
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.status', ['task_ref' => 'task-9', 'seq' => 5, 'status' => 'done']);
    expect(AgentTaskOutbox::first()->status)->toBe('in_progress');
});

it('falls back to the core card when the package handler is removed', function () {
    // a fresh inbox has no package handlers, as after the package that registered them is uninstalled
    $inbox = app()->build(TaskInbox::class);
    app()->instance(TaskInbox::class, $inbox);
    expect($inbox->handlerFor('code')->slug())->toBe('core');
    agentMeshTskAssign(kind: 'code');

    expect(WorkspaceTask::count())->toBe(1);
});

it('refuses the 21st assignment of the day with rate', function () {
    foreach (range(1, 21) as $i) {
        agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER, ref: 'task-day-'.$i);
        $this->travel(61)->seconds();
    }

    expect(AgentTaskInbox::count())->toBe(20)
        ->and(agentMeshTskSent('task.reject', fn ($p) => $p['reason'] === 'rate'))->toBeTrue();
});

function agentMeshTskThreeMembers(): void
{
    app(ProjectRoster::class)->receive(AGENT_MESH_TSK_CREATOR, [
        'project_ref' => agentMeshTskProject()->toArray(), 'version' => 2, 'title' => 'P', 'repo_hint' => null,
        'members' => [['endpoint_id' => AGENT_MESH_TSK_SELF], ['endpoint_id' => AGENT_MESH_TSK_MEMBER], ['endpoint_id' => AGENT_MESH_TSK_STRANGER]],
    ]);
}

it('lets a newer pending handover supersede the older one, and a creator handover clear it', function () {
    agentMeshTskThreeMembers();
    agentMeshTskAssign(sender: AGENT_MESH_TSK_STRANGER);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER);
    expect(AgentTaskInbox::first()->pending_handover['sender'])->toBe(AGENT_MESH_TSK_MEMBER);

    agentMeshTskAssign(sender: AGENT_MESH_TSK_CREATOR);
    expect(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_MEMBER && $p['reason'] === 'handover_refused'))->toBeTrue()
        ->and(AgentTaskInbox::first()->pending_handover)->toBeNull()
        ->and(AgentTaskInbox::first()->assigner)->toBe(AGENT_MESH_TSK_CREATOR);
});

it('rejects the older pending handover when another non-creator asks for the task', function () {
    agentMeshTskThreeMembers();
    agentMeshTskAssign(sender: AGENT_MESH_TSK_CREATOR);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_STRANGER);

    expect(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_MEMBER && $p['reason'] === 'handover_refused'))->toBeTrue()
        ->and(AgentTaskInbox::first()->pending_handover['sender'])->toBe(AGENT_MESH_TSK_STRANGER);
});

it('re-checks age, rate, and membership when the owner confirms a handover', function () {
    agentMeshTskThreeMembers();
    agentMeshTskAssign(sender: AGENT_MESH_TSK_CREATOR);
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER);
    $this->travel(8)->days();
    app(TaskInbox::class)->decideHandover(AgentTaskInbox::first(), true);
    expect(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_MEMBER && $p['reason'] === 'expired'))->toBeTrue();

    agentMeshTskAssign(sender: AGENT_MESH_TSK_STRANGER);
    app(ProjectRoster::class)->receive(AGENT_MESH_TSK_CREATOR, [
        'project_ref' => agentMeshTskProject()->toArray(), 'version' => 3, 'title' => 'P', 'repo_hint' => null,
        'members' => [['endpoint_id' => AGENT_MESH_TSK_SELF], ['endpoint_id' => AGENT_MESH_TSK_MEMBER]],
    ]);
    app(TaskInbox::class)->decideHandover(AgentTaskInbox::first(), true);
    expect(agentMeshTskSent('task.reject', fn ($p, $to) => $to === AGENT_MESH_TSK_STRANGER && $p['reason'] === 'not_member'))->toBeTrue()
        ->and(AgentTaskInbox::first()->assigner)->toBe(AGENT_MESH_TSK_CREATOR);
});

it('checks deny and the roster on update, unassign, and status', function () {
    agentMeshTskAssign(sender: AGENT_MESH_TSK_MEMBER);
    app(ProjectRoster::class)->receive(AGENT_MESH_TSK_CREATOR, [
        'project_ref' => agentMeshTskProject()->toArray(), 'version' => 2, 'title' => 'P', 'repo_hint' => null,
        'members' => [['endpoint_id' => AGENT_MESH_TSK_SELF]],
    ]);
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.update', ['task_ref' => 'task-1', 'seq' => 1, 'title' => 'removed member']);
    expect(AgentTaskInbox::first()->title)->toBe('Build login')
        ->and(AgentAuditEntry::where('summary', 'not_member')->count())->toBe(1);

    app(TaskInbox::class)->assign(AGENT_MESH_TSK_CREATOR, agentMeshTskProject(), 'task-out', 'code', 'Do');
    app(ContactOverrides::class)->deny(AGENT_MESH_TSK_CREATOR);
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.status', ['task_ref' => 'task-out', 'seq' => 1, 'status' => 'done']);
    expect(AgentTaskOutbox::where('task_ref', 'task-out')->value('status'))->toBeNull();
});

it('answers a re-sent assign for a rejected task with the stored rejection, not an ack', function () {
    agentMeshTskAssign();
    app(TaskInbox::class)->reject(AgentTaskInbox::first());
    $count = fn (string $type) => Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === $type)->count();
    $acks = $count('task.ack');
    agentMeshTskAssign();

    expect($count('task.ack'))->toBe($acks)
        ->and($count('task.reject'))->toBe(2);
});

it('ignores ack and reject on the assigner side once the task is unassigned', function () {
    $inbox = app(TaskInbox::class);
    $inbox->assign(AGENT_MESH_TSK_MEMBER, agentMeshTskProject(), 'task-9', 'code', 'Do it');
    $inbox->unassign(AGENT_MESH_TSK_MEMBER, 'task-9', 'moved');
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.reject', ['task_ref' => 'task-9', 'reason' => 'owner_rejected']);
    agentMeshTskSend(AGENT_MESH_TSK_MEMBER, 'task.ack', ['task_ref' => 'task-9', 'accepted_by_app' => 'core']);

    expect(AgentTaskOutbox::first()->state)->toBe('unassigned')
        ->and(AgentTaskOutbox::first()->accepted_by_app)->toBeNull();
    $this->getJson('/api/agent-mesh/tasks/outbox')->assertOk()->assertJsonPath('items.0.state', 'unassigned');
});

it('drops an update whose project_ref is not the task project', function () {
    agentMeshTskAssign();
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.update', [
        'task_ref' => 'task-1', 'seq' => 1, 'title' => 'other project', 'project_ref' => (new ProjectRef('tracker', 'x', AGENT_MESH_TSK_CREATOR))->toArray(),
    ]);

    expect(AgentTaskInbox::first()->title)->toBe('Build login');
});

it('leaves the frame un-acked and stores nothing when both the handler and the fallback fail', function () {
    $broken = new class extends CoreTodoHandler
    {
        public function slug(): string
        {
            return 'broken';
        }

        public function receive(AgentTaskInbox $task): string
        {
            throw new RuntimeException('handler down');
        }
    };
    app()->instance(CoreTodoHandler::class, $broken);
    app()->forgetInstance(TaskInbox::class);
    app(TaskInbox::class)->registerHandler('code', $broken);

    expect(fn () => agentMeshTskAssign(kind: 'code'))->toThrow(TaskHandlerFailed::class)
        ->and(AgentTaskInbox::count())->toBe(0)
        ->and(agentMeshTskSent('task.ack', fn () => true))->toBeFalse();
});

it('rolls a failed reopen back and acks nothing', function () {
    agentMeshTskAssign();
    agentMeshTskSend(AGENT_MESH_TSK_CREATOR, 'task.unassign', ['task_ref' => 'task-1', 'seq' => 1, 'reason' => 'x']);
    $acks = Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'task.ack')->count();
    $broken = new class extends CoreTodoHandler
    {
        public function receive(AgentTaskInbox $task): string
        {
            throw new RuntimeException('down');
        }
    };
    app()->instance(CoreTodoHandler::class, $broken);
    app()->forgetInstance(TaskInbox::class);

    expect(fn () => agentMeshTskAssign())->toThrow(TaskHandlerFailed::class)
        ->and(AgentTaskInbox::first()->state)->toBe('unassigned')
        ->and(Http::recorded(fn (Request $r) => str_contains($r->url(), '/mailbox/send') && $r['type'] === 'task.ack')->count())->toBe($acks);
});
