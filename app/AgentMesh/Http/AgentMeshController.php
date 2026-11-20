<?php

namespace App\AgentMesh\Http;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\Policy\RepoBindings;
use App\AgentMesh\ProjectRef;
use App\Support\ApiMessage;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** Owner-side JSON for the assistant UI: approval queue, audit log, deny overrides, private switch. */
class AgentMeshController
{
    public function queue(ApprovalQueue $queue): JsonResponse
    {
        return response()->json(['items' => $queue->pending()->map(fn (AgentInbound $row) => [
            'sender' => $row->sender,
            'corr_id' => $row->corr_id,
            'thread_id' => $row->thread_id,
            'project_ref' => $row->project_ref,
            'capability' => $row->capability,
            'args' => $row->args,
            'created_at' => $row->created_at?->toISOString(),
        ])->values()]);
    }

    public function approve(Request $request, ApprovalQueue $queue, string $corrId): JsonResponse
    {
        $sender = $this->endpoint($request->input('sender'));
        if ($sender === null) {
            return ApiMessage::error('agent_mesh.invalid_endpoint');
        }
        $result = $queue->approve($sender, $corrId);

        return $result['status'] === 'not_pending' ? ApiMessage::error('agent_mesh.not_pending', [], 409) : response()->json($result);
    }

    public function reject(Request $request, ApprovalQueue $queue, string $corrId): JsonResponse
    {
        $sender = $this->endpoint($request->input('sender'));
        if ($sender === null) {
            return ApiMessage::error('agent_mesh.invalid_endpoint');
        }
        $result = $queue->reject($sender, $corrId);

        return $result['status'] === 'not_pending' ? ApiMessage::error('agent_mesh.not_pending', [], 409) : response()->json($result);
    }

    /** What this node asked peers, newest first; `result` is peer data and is shown as such. */
    public function requests(Request $request): JsonResponse
    {
        $query = AgentOutbound::query()->orderByDesc('created_at')->orderByDesc('corr_id')->limit(min(200, max(1, (int) $request->query('limit', 100))));
        if (is_string($request->query('thread_id')) && $request->query('thread_id') !== '') {
            $query->where('thread_id', $request->query('thread_id'));
        }
        // cursor: the last corr_id of the previous page; pages stay stable while new requests arrive
        $before = null;
        if ($request->query('before_id') !== null) {
            $before = is_string($request->query('before_id')) ? AgentOutbound::query()->find($request->query('before_id')) : null;
            if ($before === null) {
                return ApiMessage::error('agent_mesh.unknown_cursor');
            }
        }
        if ($before !== null) {
            $query->where(fn ($q) => $q->where('created_at', '<', $before->created_at)
                ->orWhere(fn ($q) => $q->where('created_at', $before->created_at)->where('corr_id', '<', $before->corr_id)));
        }

        return response()->json(['items' => $query->get()->map(fn (AgentOutbound $row) => [
            'corr_id' => $row->corr_id,
            'peer' => $row->recipient,
            'kind' => $row->kind,
            'capability' => $row->capability,
            'project_ref' => $row->project_ref,
            'thread_id' => $row->thread_id,
            'turn' => $row->turn,
            'status' => $row->status,
            'reason' => $row->reason,
            'result' => $row->result,
            'created_at' => $row->created_at?->toISOString(),
            'answered_at' => $row->answered_at?->toISOString(),
        ])->values()]);
    }

    /** Contacts the owner denied, so the audit log can offer Deny or Allow per row. */
    public function overrides(ContactOverrides $overrides): JsonResponse
    {
        return response()->json(['denied' => $overrides->blocked()]);
    }

    public function audit(Request $request, AgentAuditLog $audit): JsonResponse
    {
        $filters = array_filter($request->only(['sender', 'capability', 'decision', 'thread_id']), 'is_string');

        return response()->json(['items' => $audit->recent($filters, min(500, max(1, (int) $request->query('limit', 200))))]);
    }

    public function override(Request $request, ContactOverrides $overrides, string $endpointId): JsonResponse
    {
        if ($this->endpoint($endpointId) === null) {
            return ApiMessage::error('agent_mesh.invalid_endpoint');
        }
        $request->boolean('deny') ? $overrides->deny($endpointId) : $overrides->clear($endpointId);

        return response()->json(['endpoint_id' => $endpointId, 'deny' => $overrides->isBlocked($endpointId)]);
    }

    public function private(Request $request, PrivateProjects $private): JsonResponse
    {
        $project = ProjectRef::tryFrom($request->input('project_ref'));
        if ($project === null) {
            return ApiMessage::error('agent_mesh.invalid_project');
        }
        $private->set($project, $request->boolean('private'));

        return response()->json(['project_ref' => $project->toArray(), 'private' => $private->isPrivate($project)]);
    }

    public function repoBindings(RepoBindings $repos): JsonResponse
    {
        return response()->json(['items' => $repos->overview()]);
    }

    public function confirmRepo(Request $request, RepoBindings $repos): JsonResponse
    {
        $project = ProjectRef::tryFrom($request->input('project_ref'));
        $path = $request->input('path');
        if ($project === null) {
            return ApiMessage::error('agent_mesh.invalid_project');
        }
        if (! is_string($path) || $path === '' || ! is_dir($path)) {
            return ApiMessage::error('agent_mesh.invalid_path');
        }
        $repos->confirm($project, $path);

        return response()->json(['project_ref' => $project->toArray(), 'bound' => $repos->bound($project)]);
    }

    public function unbindRepo(Request $request, RepoBindings $repos): JsonResponse
    {
        $project = ProjectRef::tryFrom($request->input('project_ref'));
        if ($project === null) {
            return ApiMessage::error('agent_mesh.invalid_project');
        }
        $repos->unbind($project);

        return response()->json(['project_ref' => $project->toArray(), 'bound' => null]);
    }

    private function endpoint(mixed $value): ?string
    {
        return is_string($value) && ProjectRef::isEndpointId($value) ? $value : null;
    }
}
