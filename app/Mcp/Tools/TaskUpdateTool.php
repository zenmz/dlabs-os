<?php

namespace App\Mcp\Tools;

use App\Mcp\Attributes\AllowedWithPeerData;
use App\Models\WorkspaceTask;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Support\Carbon;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

#[AllowedWithPeerData]
class TaskUpdateTool extends Tool
{
    protected string $name = 'task.update';

    protected string $description = 'Updates a workspace task\'s status or data by ID. Use to mark a task done (status "done") or change its priority/details.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'id' => $schema->integer()->description('ID of the task to update (required)'),
            'status' => $schema->string()->description('New status: todo, in_progress, done, archived'),
            'title' => $schema->string()->description('New title (optional)'),
            'description' => $schema->string()->description('New description (optional)'),
            'priority' => $schema->string()->description('New priority: low, medium, high, urgent'),
        ];
    }

    public function handle(Request $request): Response
    {
        $id = (int) $request->get('id');
        if (! $id) {
            return Response::error('Field "id" (task) is required.');
        }

        $task = WorkspaceTask::find($id);
        if (! $task) {
            return Response::error("Task with ID {$id} not found.");
        }

        $updates = [];
        if ($request->has('title') && trim((string) $request->get('title')) !== '') {
            $updates['title'] = trim((string) $request->get('title'));
        }

        if ($request->has('description')) {
            $updates['description'] = $request->get('description');
        }

        if ($request->has('priority') && in_array($request->get('priority'), ['low', 'medium', 'high', 'urgent'], true)) {
            $updates['priority'] = $request->get('priority');
        }

        if ($request->has('status') && in_array($request->get('status'), ['todo', 'in_progress', 'done', 'archived'], true)) {
            $status = $request->get('status');
            $updates['status'] = $status;
            if ($status === 'done' && ! $task->completed_at) {
                $updates['completed_at'] = Carbon::now();
            } elseif ($status !== 'done') {
                $updates['completed_at'] = null;
            }
        }

        if (! empty($updates)) {
            $task->update($updates);
        }

        return Response::json([
            'ok' => true,
            'message' => "Task ID {$task->id} updated.",
            'task' => $task->fresh(),
        ]);
    }
}
