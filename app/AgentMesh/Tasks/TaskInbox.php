<?php

namespace App\AgentMesh\Tasks;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Events\AgentInboxChanged;
use App\AgentMesh\Events\TaskEventReceived;
use App\AgentMesh\Models\AgentTaskInbox;
use App\AgentMesh\Models\AgentTaskOutbox;
use App\AgentMesh\Policy\AgentPolicy;
use App\AgentMesh\Policy\PolicyRequest;
use App\AgentMesh\Policy\RepoBindings;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;
use App\Services\P2pService;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;
use InvalidArgumentException;
use Throwable;

/** Assigning work to a person on another node (`dtask`): both the assigner's and the assignee's side. */
class TaskInbox
{
    public const APP = 'dtask';

    public const KINDS = ['code', 'spec', 'general'];

    public const STATUSES = ['todo', 'in_progress', 'review', 'blocked', 'done', 'cancelled'];

    public const HANDOVER_DAYS = 7;

    /** @var array<string, TaskKindHandler> */
    private array $handlers = [];

    public function __construct(
        private P2pService $p2p,
        private AgentPolicy $policy,
        private AgentAuditLog $audit,
        private RepoBindings $repos,
        private CoreTodoHandler $fallback,
    ) {}

    public function registerHandler(string $kind, TaskKindHandler $handler): void
    {
        if (! in_array($kind, self::KINDS, true)) {
            throw new InvalidArgumentException("Unknown task kind {$kind}.");
        }
        $this->handlers[$kind] = $handler;
    }

    public function handlerFor(string $kind): TaskKindHandler
    {
        return $this->handlers[$kind] ?? $this->fallback;
    }

    // ---- assigner side ----

    public function assign(string $assignee, ProjectRef $project, string $taskRef, string $kind, string $title, ?string $description = null, ?string $due = null, ?string $repoHint = null, string $assignedByName = ''): void
    {
        if (! in_array($kind, self::KINDS, true) || ! $this->validRef($taskRef)) {
            throw new InvalidArgumentException('The task needs a kind and a task_ref.');
        }
        $row = AgentTaskOutbox::query()->firstOrCreate(['task_ref' => $taskRef, 'assignee' => $assignee], [
            'project_key' => $project->key(), 'state' => 'sent',
        ]);
        DB::table('agent_task_outbox')->where('id', $row->id)->update(['project_ref' => json_encode($project->toArray())]);
        $row->update(['state' => 'sent', 'reason' => null, 'status' => null, 'accepted_by_app' => null]);
        $this->send($assignee, 'task.assign', $taskRef, array_filter([
            'task_ref' => $taskRef,
            'kind' => $kind,
            'title' => mb_substr($title, 0, 255),
            'description' => $description === null ? null : mb_substr($description, 0, 20000),
            'due' => $due,
            'project_ref' => $project->toArray(),
            'repo_hint' => $repoHint,
            'assigned_by' => $this->p2p->endpointId(),
            'assigned_by_name' => mb_substr($assignedByName, 0, 120),
        ], fn ($v) => $v !== null));
    }

    /** @param  array{title?: string, description?: ?string, due?: ?string}  $changes */
    public function update(string $assignee, string $taskRef, array $changes): void
    {
        $row = $this->outbox($taskRef, $assignee);
        $row->update(['seq_out' => $row->seq_out + 1]);
        $this->send($assignee, 'task.update', $taskRef, ['task_ref' => $taskRef, 'seq' => $row->seq_out, 'project_ref' => $this->projectOf($row)]
            + array_intersect_key($changes, array_flip(['title', 'description', 'due'])));
    }

    public function unassign(string $assignee, string $taskRef, string $reason): void
    {
        $row = $this->outbox($taskRef, $assignee);
        $row->update(['seq_out' => $row->seq_out + 1, 'state' => 'unassigned']);
        $this->send($assignee, 'task.unassign', $taskRef, ['task_ref' => $taskRef, 'seq' => $row->seq_out, 'project_ref' => $this->projectOf($row), 'reason' => mb_substr($reason, 0, 500)]);
    }

    // ---- assignee side: owner and handler calls ----

    public function accept(AgentTaskInbox $task): void
    {
        if ($task->state === 'review') {
            $task->update(['state' => 'accepted']);
            $this->reportStatus($task, 'todo', null, null);
        }
    }

    public function reject(AgentTaskInbox $task, RefusalReason $reason = RefusalReason::OwnerRejected): void
    {
        if (in_array($task->state, ['review', 'accepted'], true)) {
            $task->update(['state' => 'rejected', 'reject_reason' => $reason->value]);
            $this->send($task->assigner, 'task.reject', $task->task_ref, ['task_ref' => $task->task_ref, 'reason' => $reason->value]);
        }
    }

    /** Sends `task.status` to the assigner of record; never after `task.unassign`. */
    public function reportStatus(AgentTaskInbox $task, string $status, ?int $progress, ?string $note): void
    {
        $task->refresh();
        if (! in_array($status, self::STATUSES, true) || in_array($task->state, ['unassigned', 'rejected'], true)) {
            return;
        }
        $task->update(['seq_out' => $task->seq_out + 1]);
        $this->send($task->assigner, 'task.status', $task->task_ref, array_filter([
            'task_ref' => $task->task_ref,
            'seq' => $task->seq_out,
            'status' => $status,
            'progress' => $progress === null ? null : max(0, min(100, $progress)),
            'note' => $note === null ? null : mb_substr($note, 0, 2000),
        ], fn ($v) => $v !== null));
    }

    /** The owner confirms (or declines) a handover from a sender that is not the project creator. */
    public function decideHandover(AgentTaskInbox $task, bool $confirm): bool
    {
        $pending = $task->pending_handover;
        if (! is_array($pending)) {
            return false;
        }
        $task->update(['pending_handover' => null]);
        $sender = (string) $pending['sender'];
        $reason = match (true) {
            ! $confirm => RefusalReason::HandoverRefused,
            (int) ($pending['received_at'] ?? 0) < now()->subDays(self::HANDOVER_DAYS)->timestamp => RefusalReason::Expired,
            default => $this->policy->preflight($sender)
                ?? $this->policy->decideMember(new PolicyRequest($sender, 'assign', $task->projectRef())),
        };
        if ($reason !== null) {
            $this->send($sender, 'task.reject', $task->task_ref, ['task_ref' => $task->task_ref, 'reason' => $reason->value]);

            return true;
        }
        $this->handover($task, $sender, (array) $pending['payload']);

        return true;
    }

    /** Expires handovers the owner did not confirm within 7 days; called by the sweeper. */
    public function expireHandovers(): int
    {
        $count = 0;
        foreach (AgentTaskInbox::query()->whereNotNull('pending_handover')->get() as $task) {
            $at = (int) ($task->pending_handover['received_at'] ?? 0);
            if ($at > 0 && $at < now()->subDays(self::HANDOVER_DAYS)->timestamp) {
                $sender = (string) $task->pending_handover['sender'];
                $task->update(['pending_handover' => null]);
                $this->send($sender, 'task.reject', $task->task_ref, ['task_ref' => $task->task_ref, 'reason' => RefusalReason::Expired->value]);
                $count++;
            }
        }

        return $count;
    }

    /** The local repo a handler should link: the owner-confirmed binding of the project, else null (waits for the owner). */
    public function repoFor(AgentTaskInbox $task): ?string
    {
        return $this->repos->bound($task->projectRef());
    }

    // ---- inbound messages ----

    /** @param  array<string, mixed>  $frame */
    public function handleFrame(array $frame): void
    {
        $type = $frame['msg_type'] ?? null;
        $sender = $frame['sender'] ?? null;
        if (! is_string($sender) || ! ProjectRef::isEndpointId($sender) || ! is_string($type)) {
            return;
        }
        $raw = $frame['payload'] ?? null;
        $data = is_string($raw) ? json_decode($raw, true) : null;
        $id = $frame['id'] ?? null;
        $messageId = is_string($id) && $id !== '' ? self::APP.':'.$id : null;
        if (! is_array($data) || ! $this->validRef($data['task_ref'] ?? null)) {
            $this->drop($sender, $type, 'malformed', $messageId);

            return;
        }

        if ($type !== 'task.assign' && ($early = $this->policy->preflight($sender)) !== null) {
            $this->drop($sender, $type, $early->value, $messageId, 'denied');

            return;
        }

        match ($type) {
            'task.assign' => $this->receiveAssign($sender, $data, $messageId),
            'task.update', 'task.unassign' => $this->receiveChange($sender, $type, $data, $messageId),
            'task.ack', 'task.reject', 'task.status', 'task.released' => $this->receiveFromAssignee($sender, $type, $data, $messageId),
            default => null,
        };
    }

    private function receiveAssign(string $sender, array $data, ?string $messageId): void
    {
        $project = ProjectRef::tryFrom($data['project_ref'] ?? null);
        $kind = $data['kind'] ?? null;
        $title = $data['title'] ?? null;
        $description = $data['description'] ?? null;
        $due = $data['due'] ?? null;
        $repoHint = $data['repo_hint'] ?? null;
        $name = $data['assigned_by_name'] ?? '';
        if ($project === null || ! in_array($kind, self::KINDS, true) || ! is_string($title) || $title === ''
            || ($description !== null && ! is_string($description)) || ($due !== null && ! is_string($due))
            || ($repoHint !== null && ! is_string($repoHint)) || ! is_string($name)
            || ($data['assigned_by'] ?? null) !== $sender) {
            $this->drop($sender, 'task.assign', 'malformed', $messageId);

            return;
        }

        $taskRef = $data['task_ref'];
        if (($early = $this->policy->preflight($sender)) !== null) {
            $this->refuse($sender, $taskRef, $project, $early, $messageId);

            return;
        }
        if (! $this->policy->isKnown($sender)) {
            $this->drop($sender, 'task.assign', 'unknown_sender', $messageId, 'denied');

            return;
        }

        $existing = AgentTaskInbox::query()->where('project_key', $project->key())->where('task_ref', $taskRef)->first();
        if ($existing !== null && $existing->assigner === $sender && $existing->state === 'rejected') {
            $this->send($sender, 'task.reject', $taskRef, ['task_ref' => $taskRef, 'reason' => $existing->reject_reason ?? RefusalReason::OwnerRejected->value]);

            return;
        }
        if ($existing !== null && $existing->assigner === $sender && $existing->state !== 'unassigned') {
            $this->ack($existing);

            return;
        }

        if (($reason = $this->policy->decideMember(new PolicyRequest($sender, 'assign', $project))) !== null) {
            $this->refuse($sender, $taskRef, $project, $reason, $messageId);

            return;
        }

        $fields = [
            'title' => mb_substr($title, 0, 255),
            'description' => $description === null ? null : mb_substr($description, 0, 20000),
            'due' => $due === null ? null : mb_substr($due, 0, 32),
            'repo_hint' => $repoHint === null ? null : mb_substr($repoHint, 0, 512),
        ];

        if ($existing === null) {
            DB::transaction(function () use ($fields, $taskRef, $project, $sender, $name, $kind, $messageId) {
                $task = AgentTaskInbox::create($fields + [
                    'task_ref' => $taskRef, 'project_key' => $project->key(), 'project_ref' => $project->toArray(),
                    'assigner' => $sender, 'assigner_name' => mb_substr($name, 0, 120), 'kind' => $kind,
                    'handler' => $this->handlerFor($kind)->slug(), 'state' => 'review', 'seq_in' => [], 'seq_out' => 0,
                ]);
                $this->land($task, $messageId, 'assigned');
            });

            return;
        }

        if ($existing->assigner === $sender) {
            DB::transaction(function () use ($existing, $fields, $messageId) {
                $existing->update($fields + ['state' => 'review']);
                $this->land($existing, $messageId, 'reopened');
            });

            return;
        }

        $previous = is_array($existing->pending_handover) ? (string) $existing->pending_handover['sender'] : null;
        if ($previous !== null && $previous !== $sender) {
            $this->send($previous, 'task.reject', $taskRef, ['task_ref' => $taskRef, 'reason' => RefusalReason::HandoverRefused->value]);
        }

        if ($sender === $project->creator) {
            $existing->update(['pending_handover' => null]);
            $this->handover($existing, $sender, $data);

            return;
        }

        $existing->update(['pending_handover' => ['sender' => $sender, 'payload' => $data, 'received_at' => now()->timestamp]]);
        $this->audit->record(['sender' => $sender, 'kind' => 'assign', 'project' => $project, 'decision' => 'queued',
            'summary' => 'handover awaits owner', 'message_id' => $messageId]);
        AgentInboxChanged::dispatch('handover');
    }

    private function handover(AgentTaskInbox $task, string $newAssigner, array $data): void
    {
        $previous = $task->assigner;
        $reopen = $task->state === 'unassigned';
        $seq = (array) $task->seq_in;
        unset($seq[$newAssigner]);
        $task->update([
            'assigner' => $newAssigner,
            'assigner_name' => is_string($data['assigned_by_name'] ?? null) ? mb_substr($data['assigned_by_name'], 0, 120) : '',
            'seq_in' => $seq,
            'seq_out' => 0,
            'state' => $reopen ? 'review' : $task->state,
        ]);
        $this->send($previous, 'task.released', $task->task_ref, ['task_ref' => $task->task_ref, 'new_assigner' => $newAssigner]);
        if ($reopen) {
            $this->land($task, null, 'reopened');

            return;
        }
        $this->ack($task);
    }

    private function land(AgentTaskInbox $task, ?string $messageId, string $what): void
    {
        $handler = $this->handlerFor($task->kind);
        try {
            $task->update(['local_ref' => $handler->receive($task), 'handler' => $handler->slug()]);
        } catch (Throwable $e) {
            report($e);
            $handler = $this->fallback;
            try {
                $task->update(['local_ref' => $handler->receive($task), 'handler' => $handler->slug()]);
            } catch (Throwable $fallback) {
                throw new TaskHandlerFailed('No handler could take the task.', 0, $fallback);
            }
        }
        $this->audit->record(['sender' => $task->assigner, 'kind' => 'assign', 'project' => $task->projectRef(),
            'decision' => 'queued', 'summary' => $what, 'message_id' => $messageId]);
        DB::afterCommit(function () use ($task) {
            $this->ack($task);
            AgentInboxChanged::dispatch('task');
        });
    }

    private function receiveChange(string $sender, string $type, array $data, ?string $messageId): void
    {
        $seq = $data['seq'] ?? null;
        $project = array_key_exists('project_ref', $data) ? ProjectRef::tryFrom($data['project_ref']) : null;
        if (array_key_exists('project_ref', $data) && $project === null) {
            $this->drop($sender, $type, 'malformed', $messageId);

            return;
        }
        $query = AgentTaskInbox::query()->where('task_ref', $data['task_ref'])->where('assigner', $sender);
        $task = ($project !== null ? $query->where('project_key', $project->key()) : $query)->first();
        if ($task === null || ! is_int($seq) || $seq < 1) {
            $this->drop($sender, $type, $task === null ? 'not_assigner' : 'malformed', $messageId);

            return;
        }
        if (! $this->policy->isMember($sender, $task->projectRef())) {
            $this->drop($sender, $type, RefusalReason::NotMember->value, $messageId, 'denied');

            return;
        }

        $applied = DB::transaction(function () use ($task, $sender, $seq) {
            $row = AgentTaskInbox::query()->lockForUpdate()->find($task->id);
            $last = (int) (((array) $row->seq_in)[$sender] ?? 0);
            if ($seq <= $last) {
                return false;
            }
            $row->update(['seq_in' => array_merge((array) $row->seq_in, [$sender => $seq])]);

            return true;
        }, 5);
        if (! $applied) {
            return;
        }

        $handler = $this->handlerFor($task->kind);
        if ($type === 'task.update') {
            $changes = [];
            foreach (['title' => 255, 'description' => 20000, 'due' => 32] as $field => $max) {
                if (array_key_exists($field, $data) && (is_string($data[$field]) || ($field !== 'title' && $data[$field] === null))) {
                    $changes[$field] = is_string($data[$field]) ? mb_substr($data[$field], 0, $max) : null;
                }
            }
            $task->update($changes);
            $handler->update($task, $changes);
        } else {
            $task->update(['state' => 'unassigned']);
            $handler->unassign($task, is_string($data['reason'] ?? null) ? mb_substr($data['reason'], 0, 500) : '');
        }
        AgentInboxChanged::dispatch('task');
    }

    private function receiveFromAssignee(string $sender, string $type, array $data, ?string $messageId): void
    {
        $row = AgentTaskOutbox::query()->where('task_ref', $data['task_ref'])->where('assignee', $sender)->first();
        if ($row === null) {
            $this->drop($sender, $type, 'unmatched', $messageId);

            return;
        }

        $payload = ['task_ref' => $data['task_ref']];
        if (in_array($row->state, ['unassigned', 'released'], true) && $type !== 'task.released') {
            return;
        }
        if ($type === 'task.status') {
            $seq = $data['seq'] ?? null;
            $status = $data['status'] ?? null;
            $progress = $data['progress'] ?? null;
            $note = $data['note'] ?? null;
            if (! is_int($seq) || ! in_array($status, self::STATUSES, true)
                || ($progress !== null && (! is_int($progress) || $progress < 0 || $progress > 100))
                || ($note !== null && ! is_string($note)) || in_array($row->state, ['unassigned', 'released'], true)
                || $seq <= $row->seq_in) {
                return;
            }
            $row->update(['seq_in' => $seq, 'status' => $status, 'progress' => $progress, 'note' => $note === null ? null : mb_substr($note, 0, 2000)]);
            $payload += ['seq' => $seq, 'status' => $status, 'progress' => $progress, 'note' => $row->note];
        } elseif ($type === 'task.ack') {
            $app = $data['accepted_by_app'] ?? null;
            if (! is_string($app) || ! preg_match('/^[a-z0-9][a-z0-9_-]{0,63}$/', $app)) {
                return;
            }
            $row->update(['state' => 'acked', 'accepted_by_app' => $app]);
            $payload['accepted_by_app'] = $app;
        } elseif ($type === 'task.reject') {
            $reason = is_string($data['reason'] ?? null) ? RefusalReason::tryFrom($data['reason']) : null;
            if ($reason === null) {
                return;
            }
            $row->update(['state' => 'rejected', 'reason' => $reason->value]);
            $payload['reason'] = $reason->value;
        } else {
            $new = $data['new_assigner'] ?? null;
            if (! is_string($new) || ! ProjectRef::isEndpointId($new)) {
                return;
            }
            $row->update(['state' => 'released']);
            $payload['new_assigner'] = $new;
        }

        try {
            TaskEventReceived::dispatch($type, $data['task_ref'], $sender, $payload);
        } catch (Throwable $e) {
            report($e);
        }
    }

    private function refuse(string $sender, string $taskRef, ProjectRef $project, RefusalReason $reason, ?string $messageId): void
    {
        $this->policy->auditRefusal(['sender' => $sender, 'kind' => 'assign', 'project' => $project,
            'decision' => 'rejected', 'reason' => $reason, 'message_id' => $messageId]);
        $this->send($sender, 'task.reject', $taskRef, ['task_ref' => $taskRef, 'reason' => $reason->value]);
    }

    private function ack(AgentTaskInbox $task): void
    {
        $this->send($task->assigner, 'task.ack', $task->task_ref, ['task_ref' => $task->task_ref, 'accepted_by_app' => $task->handler]);
    }

    private function drop(string $sender, string $type, string $cause, ?string $messageId, string $decision = 'dropped'): void
    {
        $this->policy->auditRefusal(['sender' => mb_substr($sender, 0, 64), 'kind' => mb_substr($type, 0, 32),
            'decision' => $decision, 'summary' => $cause, 'message_id' => $messageId]);
    }

    private function projectOf(AgentTaskOutbox $row): ?array
    {
        $ref = DB::table('agent_task_outbox')->where('id', $row->id)->value('project_ref');

        return is_string($ref) ? json_decode($ref, true) : null;
    }

    private function outbox(string $taskRef, string $assignee): AgentTaskOutbox
    {
        $row = AgentTaskOutbox::query()->where('task_ref', $taskRef)->where('assignee', $assignee)->first();
        if ($row === null || in_array($row->state, ['released', 'rejected'], true)) {
            throw new InvalidArgumentException('This node is not the assigner of record for that task.');
        }

        return $row;
    }

    private function validRef(mixed $ref): bool
    {
        return is_string($ref) && preg_match('/^[A-Za-z0-9:._-]{1,128}$/', $ref) === 1;
    }

    private function send(string $recipient, string $type, string $taskRef, array $payload): void
    {
        try {
            $this->p2p->mailboxSend($recipient, self::APP, $type, $type.':'.$taskRef.':'.Str::ulid(), $payload);
        } catch (Throwable $e) {
            report($e);
        }
    }
}
