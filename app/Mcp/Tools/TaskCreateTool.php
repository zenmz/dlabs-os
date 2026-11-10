<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceTask;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Support\Carbon;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class TaskCreateTool extends Tool
{
    protected string $name = 'task.create';

    protected string $description = 'Membuat tugas/action item baru di workspace to-do list. Membutuhkan title, dan opsional description, priority, due_date, tags.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'title' => $schema->string()->description('Judul ringkas tugas (wajib)'),
            'description' => $schema->string()->description('Deskripsi atau rincian langkah kerja'),
            'priority' => $schema->string()->description('Tingkat prioritas: low, medium, high, urgent (bawaan: medium)'),
            'due_date' => $schema->string()->description('Batas waktu pengerjaan dalam format YYYY-MM-DD'),
            'tags' => $schema->array()->description('Array tag atau kategori (misal ["backend", "docs"])'),
        ];
    }

    public function handle(Request $request): Response
    {
        $title = trim((string) $request->get('title'));
        if ($title === '') {
            return Response::error('Field "title" wajib diisi.');
        }

        $priority = in_array($request->get('priority'), ['low', 'medium', 'high', 'urgent'], true)
            ? $request->get('priority')
            : 'medium';

        $dueDate = null;
        if ($request->get('due_date')) {
            try {
                $dueDate = Carbon::parse($request->get('due_date'))->toDateString();
            } catch (\Throwable) {
                // Abaikan parsing error, jadikan null
            }
        }

        $task = WorkspaceTask::create([
            'title' => $title,
            'description' => $request->get('description'),
            'status' => 'todo',
            'priority' => $priority,
            'due_date' => $dueDate,
            'tags' => is_array($request->get('tags')) ? array_values($request->get('tags')) : null,
            'metadata' => ['created_via' => 'mcp_agent'],
        ]);

        return Response::json([
            'ok' => true,
            'message' => "Tugas \"{$task->title}\" berhasil dicatat (ID: {$task->id}).",
            'task' => $task,
        ]);
    }
}
