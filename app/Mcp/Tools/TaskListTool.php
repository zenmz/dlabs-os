<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Policy\Defaults;
use App\Models\WorkspaceTask;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class TaskListTool extends Tool
{
    protected string $name = 'task.list';

    protected string $description = 'Lists workspace tasks (todo). Can filter by status (todo, in_progress, done) or priority (low, medium, high, urgent).';

    public function schema(JsonSchema $schema): array
    {
        return [
            'status' => $schema->string()->description('Task status filter: todo, in_progress, done, or leave empty for all'),
            'priority' => $schema->string()->description('Priority filter: low, medium, high, urgent'),
            'limit' => $schema->integer()->description('Maximum number of tasks to return (default: 20)'),
        ];
    }

    public function handle(Request $request): Response
    {
        $status = $request->get('status');
        $priority = $request->get('priority');
        $limit = max(1, min((int) ($request->get('limit') ?: 20), 100));

        $query = WorkspaceTask::query();

        if ($status) {
            $query->where('status', $status);
        }

        if ($priority) {
            $query->where('priority', $priority);
        }

        $tasks = $query->orderByRaw("CASE WHEN status = 'done' THEN 1 ELSE 0 END")
            ->orderBy('due_date', 'asc')
            ->orderBy('created_at', 'desc')
            ->limit($limit)
            ->get();
        if ($tasks->contains(fn (WorkspaceTask $t) => isset($t->metadata['p2p_task_ref']) || isset($t->metadata['p2p_provenance']) || isset($t->metadata['p2p_shared_board']))) {
            Defaults::taint()->markTainted();
        }

        return Response::json([
            'tasks' => $tasks,
            'summary' => [
                'total' => WorkspaceTask::count(),
                'todo' => WorkspaceTask::where('status', 'todo')->count(),
                'in_progress' => WorkspaceTask::where('status', 'in_progress')->count(),
                'done' => WorkspaceTask::where('status', 'done')->count(),
            ],
        ]);
    }
}
