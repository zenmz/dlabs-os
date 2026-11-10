<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceTask;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Support\Carbon;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

class TaskUpdateTool extends Tool
{
    protected string $name = 'task.update';

    protected string $description = 'Memperbarui status atau data tugas workspace berdasarkan ID. Gunakan saat ingin menandai tugas selesai (status "done") atau mengubah prioritas/detail.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'id' => $schema->integer()->description('ID tugas yang ingin diperbarui (wajib)'),
            'status' => $schema->string()->description('Status baru: todo, in_progress, done, archived'),
            'title' => $schema->string()->description('Judul baru (opsional)'),
            'description' => $schema->string()->description('Deskripsi baru (opsional)'),
            'priority' => $schema->string()->description('Prioritas baru: low, medium, high, urgent'),
        ];
    }

    public function handle(Request $request): Response
    {
        $id = (int) $request->get('id');
        if (! $id) {
            return Response::error('Field "id" tugas wajib diisi.');
        }

        $task = WorkspaceTask::find($id);
        if (! $task) {
            return Response::error("Tugas dengan ID {$id} tidak ditemukan.");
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
            'message' => "Tugas ID {$task->id} berhasil diperbarui.",
            'task' => $task->fresh(),
        ]);
    }
}
