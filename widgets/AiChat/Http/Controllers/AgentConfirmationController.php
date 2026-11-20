<?php

namespace App\Widgets\AiChat\Http\Controllers;

use App\AgentMesh\Policy\AgentPolicy;
use App\Http\Controllers\Controller;
use App\Widgets\AiChat\Models\AgentConfirmation;
use App\Widgets\AiChat\Services\AgentConfirmations;
use Illuminate\Http\JsonResponse;

class AgentConfirmationController extends Controller
{
    public function __construct()
    {
        abort_unless(AgentPolicy::enabled(), 404);
    }

    public function index(AgentConfirmations $confirmations): JsonResponse
    {
        return response()->json(['confirmations' => array_map(fn (AgentConfirmation $row) => $this->present($row), $confirmations->pending())]);
    }

    public function approve(AgentConfirmations $confirmations, string $id): JsonResponse
    {
        $row = $confirmations->approve($id);

        return $row === null
            ? response()->json(['message' => __('agent_mesh.confirmation_gone')], 409)
            : response()->json(['confirmation' => $this->present($row)]);
    }

    public function reject(AgentConfirmations $confirmations, string $id): JsonResponse
    {
        $row = $confirmations->reject($id);

        return $row === null
            ? response()->json(['message' => __('agent_mesh.confirmation_gone')], 409)
            : response()->json(['confirmation' => $this->present($row)]);
    }

    /** @return array<string, mixed> */
    private function present(AgentConfirmation $row): array
    {
        return [
            'id' => $row->id,
            'kind' => $row->kind,
            'question' => $row->question,
            'thread_id' => $row->thread_id,
            'target' => $row->target,
            'peer' => $row->peer,
            'capability' => $row->capability,
            'project_ref' => $row->project_ref,
            'args' => $row->args,
            'summary' => $row->summary,
            'status' => $row->status,
            'corr_id' => $row->corr_id,
            'result' => $row->result,
            'created_at' => $row->created_at?->toIso8601String(),
        ];
    }
}
