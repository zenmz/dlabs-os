<?php

namespace App\AgentMesh\Http;

use App\AgentMesh\Models\AgentThread;
use App\AgentMesh\Threads\AgentThreads;
use App\Support\ApiMessage;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;

/** Owner-side thread monitor: live and closed threads, their turns, and the stop button. */
class ThreadController
{
    public function index(Request $request): JsonResponse
    {
        $query = AgentThread::query()->orderByDesc('updated_at')->limit(200);
        if (in_array($request->query('state'), ['live', 'waiting', 'closed'], true)) {
            $query->where('state', $request->query('state'));
        }

        return response()->json(['items' => $query->get()]);
    }

    public function show(int $id): JsonResponse
    {
        $thread = AgentThread::query()->find($id);
        if ($thread === null) {
            return ApiMessage::error('agent_mesh.thread_not_found', [], 404);
        }

        return response()->json([
            'thread' => $thread,
            'turns' => DB::table('agent_thread_turns')->where('agent_thread_id', $thread->id)->orderBy('turn')->orderBy('id')->get(),
        ]);
    }

    public function stop(AgentThreads $threads, int $id): JsonResponse
    {
        return $threads->stop($id)
            ? response()->json(['id' => $id, 'state' => 'closed', 'close_reason' => 'stopped'])
            : ApiMessage::error('agent_mesh.thread_not_live', [], 409);
    }
}
