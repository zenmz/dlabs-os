<?php

namespace App\AgentMesh\Audit;

use App\AgentMesh\Models\AgentAuditEntry;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Database\UniqueConstraintViolationException;

/** Local, never-synced record of every agent request from a peer, read by the owner's assistant. */
class AgentAuditLog
{
    public const INPUT_MAX = 4000;

    /**
     * `(sender, message_id)` (message_id = mailbox `{app}:{id}`) makes a redelivered message land once.
     *
     * @param  array{sender: string, kind: string, decision: string, project?: ?ProjectRef, thread_id?: ?string, corr_id?: ?string,
     *     message_id?: ?string, capability?: ?string, input?: mixed, reason?: RefusalReason|string|null, summary?: ?string,
     *     tools?: ?array, cost?: float}  $entry
     */
    public function record(array $entry): ?AgentAuditEntry
    {
        $reason = $entry['reason'] ?? null;
        $input = $entry['input'] ?? null;
        if ($input !== null && ! is_string($input)) {
            $input = json_encode($input, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
        }

        $project = $entry['project'] ?? null;

        try {
            return AgentAuditEntry::create([
                'at' => now(),
                'sender' => $entry['sender'],
                'project_key' => $project?->key(),
                'project_provider' => $project?->provider,
                'project_uid' => $project?->uid,
                'project_creator' => $project?->creator,
                'thread_id' => $entry['thread_id'] ?? null,
                'corr_id' => $entry['corr_id'] ?? null,
                'message_id' => $entry['message_id'] ?? null,
                'kind' => $entry['kind'],
                'capability' => $entry['capability'] ?? null,
                'input' => $input === null ? null : mb_substr((string) $input, 0, self::INPUT_MAX),
                'decision' => $entry['decision'],
                'reason' => $reason instanceof RefusalReason ? $reason->value : $reason,
                'summary' => $entry['summary'] ?? null,
                'tools' => $entry['tools'] ?? null,
                'cost' => $entry['cost'] ?? 0,
            ]);
        } catch (UniqueConstraintViolationException) {
            return null;
        }
    }

    /**
     * Adds the later stages of a logged request; the policy `decision` and `reason` stay as first written.
     *
     * @param  array{owner_decision?: string, result?: string, summary?: string, tools?: array, cost?: float}  $changes
     */
    public function complete(string $sender, string $corrId, array $changes): void
    {
        $changes = array_intersect_key($changes, array_flip(['owner_decision', 'result', 'summary', 'tools', 'cost']));
        if ($changes === []) {
            return;
        }

        AgentAuditEntry::query()
            ->where('sender', $sender)
            ->where('corr_id', $corrId)
            ->latest('id')
            ->first()?->update($changes);
    }

    /** Retention: entries older than `$days`, then the oldest beyond `$maxRows`; entries carrying an owner decision are kept. */
    public function prune(int $days = 90, int $maxRows = 100_000): int
    {
        $deleted = AgentAuditEntry::query()->whereNull('owner_decision')->where('at', '<', now()->subDays($days))->delete();
        $cutoff = AgentAuditEntry::query()->whereNull('owner_decision')->orderByDesc('id')->skip($maxRows)->value('id');
        if ($cutoff !== null) {
            $deleted += AgentAuditEntry::query()->whereNull('owner_decision')->where('id', '<=', $cutoff)->delete();
        }

        return $deleted;
    }

    /**
     * @param  array{sender?: string, capability?: string, decision?: string, thread_id?: string}  $filters
     * @return Collection<int, AgentAuditEntry>
     */
    public function recent(array $filters = [], int $limit = 200): Collection
    {
        $query = AgentAuditEntry::query()->orderByDesc('at')->orderByDesc('id')->limit($limit);
        foreach (['sender', 'capability', 'decision', 'thread_id'] as $field) {
            if (($filters[$field] ?? '') !== '') {
                $query->where($field, $filters[$field]);
            }
        }

        return $query->get();
    }
}
