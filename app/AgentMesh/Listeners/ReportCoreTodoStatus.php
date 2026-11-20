<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Models\AgentTaskInbox;
use App\AgentMesh\Tasks\CoreTodoHandler;
use App\AgentMesh\Tasks\TaskInbox;
use App\Models\WorkspaceTask;
use Throwable;

/** A core `todo` card that came from a peer reports its status changes back to the assigner. */
class ReportCoreTodoStatus
{
    public function __construct(private TaskInbox $inbox) {}

    public function __invoke(WorkspaceTask $card): void
    {
        $id = $card->metadata['p2p_task_inbox_id'] ?? null;
        if (! is_int($id) || ! $card->wasChanged('status')) {
            return;
        }

        try {
            $task = AgentTaskInbox::query()->find($id);
            $status = CoreTodoHandler::STATUS_MAP[$card->status] ?? null;
            if ($task !== null && $task->handler === 'core' && $status !== null) {
                if ($task->state === 'review') {
                    $this->inbox->accept($task);
                }
                $this->inbox->reportStatus($task, $status, null, null);
            }
        } catch (Throwable $e) {
            report($e);
        }
    }
}
