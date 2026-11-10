<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceTask;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class TaskListTool extends Tool
{
    protected string $name = 'task.list';

    protected string $description = 'Melihat daftar tugas (workspace tasks/todo). Boleh memfilter berdasarkan status (todo, in_progress, done) atau prioritas (low, medium, high, urgent).';

    public function schema(JsonSchema $schema): array
    {
        return [
            'status' => $schema->string()->description('Filter status tugas: todo, in_progress, done, atau kosongkan untuk semua'),
            'priority' => $schema->string()->description('Filter prioritas: low, medium, high, urgent'),
            'limit' => $schema->integer()->description('Jumlah maksimal tugas yang diambil (bawaan: 20)'),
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
