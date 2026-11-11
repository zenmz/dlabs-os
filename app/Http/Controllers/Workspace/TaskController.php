<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\WorkspaceTask;
use App\Services\P2pTaskHandoverService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Carbon;

class TaskController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        $query = WorkspaceTask::query();

        if ($request->filled('status')) {
            $query->where('status', $request->query('status'));
        }

        if ($request->filled('priority')) {
            $query->where('priority', $request->query('priority'));
        }

        if ($request->filled('search')) {
            $search = '%'.$request->query('search').'%';
            $query->where(function ($q) use ($search) {
                $q->where('title', 'like', $search)
                    ->orWhere('description', 'like', $search);
            });
        }

        $tasks = $query->orderByRaw("CASE WHEN status = 'done' THEN 1 ELSE 0 END")
            ->orderBy('due_date', 'asc')
            ->orderBy('created_at', 'desc')
            ->get();

        return response()->json([
            'tasks' => $tasks,
            'summary' => [
                'total' => WorkspaceTask::count(),
                'todo' => WorkspaceTask::where('status', 'todo')->count(),
                'in_progress' => WorkspaceTask::where('status', 'in_progress')->count(),
                'done' => WorkspaceTask::where('status', 'done')->count(),
            ],
        ]);
    }

    public function store(Request $request): JsonResponse
    {
        $data = $request->validate([
            'title' => ['required', 'string', 'max:255'],
            'description' => ['nullable', 'string'],
            'status' => ['nullable', 'string', 'in:todo,in_progress,done,archived'],
            'priority' => ['nullable', 'string', 'in:low,medium,high,urgent'],
            'due_date' => ['nullable', 'date'],
            'tags' => ['nullable', 'array'],
            'tags.*' => ['string'],
            'metadata' => ['nullable', 'array'],
        ]);

        $data['status'] = $data['status'] ?? 'todo';
        $data['priority'] = $data['priority'] ?? 'medium';

        if ($data['status'] === 'done') {
            $data['completed_at'] = Carbon::now();
        }

        $task = WorkspaceTask::create($data);

        return response()->json($task, 201);
    }

    public function show(WorkspaceTask $task): JsonResponse
    {
        return response()->json($task);
    }

    public function update(Request $request, WorkspaceTask $task): JsonResponse
    {
        $data = $request->validate([
            'title' => ['sometimes', 'required', 'string', 'max:255'],
            'description' => ['nullable', 'string'],
            'status' => ['sometimes', 'string', 'in:todo,in_progress,done,archived'],
            'priority' => ['sometimes', 'string', 'in:low,medium,high,urgent'],
            'due_date' => ['nullable', 'date'],
            'tags' => ['nullable', 'array'],
            'tags.*' => ['string'],
            'metadata' => ['nullable', 'array'],
        ]);

        if (isset($data['status'])) {
            if ($data['status'] === 'done' && ! $task->completed_at) {
                $data['completed_at'] = Carbon::now();
            } elseif ($data['status'] !== 'done') {
                $data['completed_at'] = null;
            }
        }

        $task->update($data);

        return response()->json($task);
    }

    public function toggle(WorkspaceTask $task): JsonResponse
    {
        $newStatus = $task->status === 'done' ? 'todo' : 'done';
        $task->update([
            'status' => $newStatus,
            'completed_at' => $newStatus === 'done' ? Carbon::now() : null,
        ]);

        return response()->json($task);
    }

    public function destroy(WorkspaceTask $task): JsonResponse
    {
        $task->delete();

        return response()->json(['message' => 'Tugas berhasil dihapus.']);
    }

    public function delegate(Request $request, WorkspaceTask $task, P2pTaskHandoverService $handover): JsonResponse
    {
        $data = $request->validate([
            'peer' => ['required', 'string'],
            'instructions' => ['nullable', 'string', 'max:1000'],
        ]);

        $result = $handover->delegateTask($task->id, $data['peer'], $data['instructions'] ?? null);

        return response()->json($result);
    }
}
