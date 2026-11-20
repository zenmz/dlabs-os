<?php

namespace App\AgentMesh\Http;

use App\AgentMesh\Models\AgentTaskInbox;
use App\AgentMesh\Models\AgentTaskOutbox;
use App\AgentMesh\Tasks\TaskInbox;
use App\Support\ApiMessage;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** Owner-side review of tasks from peers: accept, reject, and handover confirmation. */
class TaskInboxController
{
    public function index(): JsonResponse
    {
        return response()->json(['items' => AgentTaskInbox::query()->orderByDesc('updated_at')->limit(200)->get()]);
    }

    /** The assigner side: each assigned task with its last status, rejection, or release. */
    public function outbox(): JsonResponse
    {
        return response()->json(['items' => AgentTaskOutbox::query()->orderByDesc('updated_at')->limit(200)->get()]);
    }

    public function accept(TaskInbox $inbox, int $id): JsonResponse
    {
        $task = AgentTaskInbox::query()->find($id);
        if ($task === null || $task->state !== 'review') {
            return ApiMessage::error('agent_mesh.not_pending', [], 409);
        }
        $inbox->accept($task);

        return response()->json(['id' => $id, 'state' => $task->refresh()->state]);
    }

    public function reject(TaskInbox $inbox, int $id): JsonResponse
    {
        $task = AgentTaskInbox::query()->find($id);
        if ($task === null || ! in_array($task->state, ['review', 'accepted'], true)) {
            return ApiMessage::error('agent_mesh.not_pending', [], 409);
        }
        $inbox->reject($task);

        return response()->json(['id' => $id, 'state' => $task->refresh()->state]);
    }

    public function handover(Request $request, TaskInbox $inbox, int $id): JsonResponse
    {
        $task = AgentTaskInbox::query()->find($id);
        if ($task === null || ! $inbox->decideHandover($task, $request->boolean('confirm'))) {
            return ApiMessage::error('agent_mesh.not_pending', [], 409);
        }

        return response()->json(['id' => $id, 'assigner' => $task->refresh()->assigner]);
    }
}
