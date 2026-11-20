<?php

namespace App\AgentMesh\Tasks;

use App\AgentMesh\Models\AgentTaskInbox;
use App\Models\WorkspaceTask;

/** Fallback for a `kind` no package handles: a core `todo` card that carries `metadata.p2p_task_ref`; changes made here are quiet so only the owner's edits report status. */
class CoreTodoHandler implements TaskKindHandler
{
    public const STATUS_MAP = ['todo' => 'todo', 'in_progress' => 'in_progress', 'done' => 'done', 'archived' => 'cancelled'];

    public function slug(): string
    {
        return 'core';
    }

    public function receive(AgentTaskInbox $task): string
    {
        $card = $task->local_ref !== null ? WorkspaceTask::query()->find((int) $task->local_ref) : null;
        $card ??= WorkspaceTask::query()->where('metadata->p2p_task_ref', $task->task_ref)
            ->where('metadata->p2p_task_inbox_id', $task->id)->first();
        $fields = [
            'title' => $task->title,
            'description' => $task->description,
            'status' => 'todo',
            'priority' => 'medium',
            'tags' => ['p2p', 'assigned'],
            'metadata' => ['p2p_task_ref' => $task->task_ref, 'p2p_task_inbox_id' => $task->id, 'p2p_assigner' => $task->assigner],
        ];
        $card === null ? $card = WorkspaceTask::create($fields) : $card->updateQuietly($fields);

        return (string) $card->id;
    }

    public function update(AgentTaskInbox $task, array $changes): void
    {
        $card = WorkspaceTask::query()->find((int) $task->local_ref);
        $card?->updateQuietly(array_intersect_key($changes, array_flip(['title', 'description'])));
    }

    public function unassign(AgentTaskInbox $task, string $reason): void
    {
        WorkspaceTask::query()->find((int) $task->local_ref)?->updateQuietly(['status' => 'archived']);
    }
}
