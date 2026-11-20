<?php

namespace App\Widgets\AiChat\Services;

use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Caller;
use App\Widgets\AiChat\Models\AgentConfirmation;
use Illuminate\Support\Facades\DB;

/**
 * Owner confirmation for actions the assistant proposes (local invoke or a peer action request). The model can only
 * propose; the owner's approve in the panel runs it, so a peer text can never trigger an action by itself.
 */
class AgentConfirmations
{
    public const TTL_HOURS = 24;

    public function __construct(private AgentRegistry $registry, private AgentMeshClient $mesh) {}

    /** @param  array<string, mixed>  $args */
    public function propose(?string $peer, string $capability, ?ProjectRef $project, array $args, string $summary): AgentConfirmation
    {
        return AgentConfirmation::create([
            'target' => $peer === null ? 'local' : 'peer',
            'peer' => $peer,
            'capability' => $capability,
            'project_ref' => $project?->toArray(),
            'args' => $args,
            'summary' => mb_substr(trim($summary) !== '' ? trim($summary) : $capability, 0, 500),
            'status' => 'pending',
        ]);
    }

    /** @return list<AgentConfirmation> */
    public function pending(): array
    {
        $this->expire();

        return AgentConfirmation::query()->where('status', 'pending')->orderBy('created_at')->get()->all();
    }

    public function approve(string $id): ?AgentConfirmation
    {
        $this->expire();
        $row = $this->claim($id, 'running');
        if ($row === null) {
            return null;
        }

        $result = $row->target === 'local'
            ? $this->registry->invoke($row->capability, $row->args, Caller::owner())
            : $this->mesh->requestAction((string) $row->peer, $row->capability, ProjectRef::fromArray($row->project_ref), $row->args);
        $row->update(['status' => 'sent', 'corr_id' => $result->corrId, 'result' => $this->resultArray($result)]);

        return $row;
    }

    public function reject(string $id): ?AgentConfirmation
    {
        return $this->claim($id, 'rejected');
    }

    private function claim(string $id, string $status): ?AgentConfirmation
    {
        $claimed = DB::table('ai_chat_agent_confirmations')->where('id', $id)->where('status', 'pending')
            ->update(['status' => $status, 'decided_at' => now(), 'updated_at' => now()]);

        return $claimed === 1 ? AgentConfirmation::query()->find($id) : null;
    }

    private function expire(): void
    {
        DB::table('ai_chat_agent_confirmations')->where('status', 'pending')->where('created_at', '<', now()->subHours(self::TTL_HOURS))
            ->update(['status' => 'expired', 'updated_at' => now()]);
    }

    /** @return array<string, mixed> */
    private function resultArray(AgentResult $result): array
    {
        return array_filter(['status' => $result->status, 'reason' => $result->reason?->value, 'result' => $result->result], fn ($v) => $v !== null);
    }
}
