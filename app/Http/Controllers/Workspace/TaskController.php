<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\WorkspaceTask;
use App\Services\P2pTaskHandoverService;
use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Carbon;

class TaskController extends Controller
{
    public function __construct(
        private ?WorkspaceActivityLogger $logger = null,
    ) {}

    private function getLogger(): ?WorkspaceActivityLogger
    {
        if ($this->logger === null) {
            try {
                $this->logger = app(WorkspaceActivityLogger::class);
            } catch (\Throwable) {
                // Ignore if the container is not ready
            }
        }

        return $this->logger;
    }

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

        $this->getLogger()?->logTask(
            type: 'task_created',
            task: $task,
            actorType: 'user',
            actorName: 'Desktop User',
            summary: "Tugas '{$task->title}' dibuat.",
            details: ['status' => $task->status, 'priority' => $task->priority]
        );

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

        $oldStatus = $task->status;
        $task->update($data);

        if (isset($data['status']) && $data['status'] !== $oldStatus) {
            $this->getLogger()?->logTask(
                type: 'task_status_changed',
                task: $task,
                actorType: 'user',
                actorName: 'Desktop User',
                summary: "Task '{$task->title}' status changed from {$oldStatus} to {$task->status}.",
                details: ['old_status' => $oldStatus, 'new_status' => $task->status]
            );
        }

        return response()->json($task);
    }

    public function toggle(WorkspaceTask $task): JsonResponse
    {
        $oldStatus = $task->status;
        $newStatus = $task->status === 'done' ? 'todo' : 'done';
        $task->update([
            'status' => $newStatus,
            'completed_at' => $newStatus === 'done' ? Carbon::now() : null,
        ]);

        $this->getLogger()?->logTask(
            type: 'task_status_changed',
            task: $task,
            actorType: 'user',
            actorName: 'Desktop User',
            summary: "Task '{$task->title}' status moved to {$newStatus}.",
            details: ['old_status' => $oldStatus, 'new_status' => $newStatus],
            severity: $newStatus === 'done' ? 'success' : 'info'
        );

        return response()->json($task);
    }

    public function destroy(WorkspaceTask $task): JsonResponse
    {
        $this->getLogger()?->logTask(
            type: 'task_deleted',
            task: $task,
            actorType: 'user',
            actorName: 'Desktop User',
            summary: "Tugas '{$task->title}' dihapus.",
            severity: 'warning'
        );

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

    public function syncRemote(Request $request): JsonResponse
    {
        $data = $request->validate([
            'uuid' => ['required', 'string', 'max:64'],
            'title' => ['required', 'string', 'max:255'],
            'description' => ['nullable', 'string'],
            'status' => ['nullable', 'string', 'in:todo,in_progress,done,archived'],
            'priority' => ['nullable', 'string', 'in:low,medium,high,urgent'],
            'due_date' => ['nullable', 'date'],
            'tags' => ['nullable', 'array'],
            'metadata' => ['nullable', 'array'],
            'updated_at' => ['nullable', 'date'],
        ]);

        $task = WorkspaceTask::where('uuid', $data['uuid'])->first();
        if ($task && ! empty($data['updated_at'])) {
            $remoteTime = Carbon::parse($data['updated_at']);
            if ($task->updated_at && $task->updated_at->isAfter($remoteTime)) {
                return response()->json(['ok' => true, 'task' => $task, 'applied' => false]);
            }
        }

        $fields = [
            'title' => $data['title'],
            'description' => $data['description'] ?? null,
            'status' => $data['status'] ?? 'todo',
            'priority' => $data['priority'] ?? 'medium',
            'due_date' => $data['due_date'] ?? null,
            'tags' => $data['tags'] ?? null,
            // written through the shared board by a peer: the owner assistant treats its text as member-written
            'metadata' => ['p2p_shared_board' => true] + ($data['metadata'] ?? []),
        ];

        if ($fields['status'] === 'done') {
            $fields['completed_at'] = Carbon::now();
        } else {
            $fields['completed_at'] = null;
        }

        $task = WorkspaceTask::updateOrCreate(['uuid' => $data['uuid']], $fields);

        return response()->json(['ok' => true, 'task' => $task, 'applied' => true]);
    }
}
