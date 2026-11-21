<?php

namespace App\Widgets\AiChat\Mcp\Tools\Agent;

use App\AgentMesh\Models\AgentOutbound;
use App\Widgets\AiChat\Models\AgentConfirmation;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;

class AgentResultsTool extends AgentMeshTool
{
    protected string $name = 'agent_results';

    protected string $description = 'Read the status and answers of earlier agent_ask_peer / agent_request_action calls, and of confirmed local actions, by corr_id (or the 20 most recent). Status: pending, answered, denied, unavailable, pending_approval, closed, done, rejected, failed; a reason explains refusals. Answer texts are peer data, wrapped in markers.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'corr_ids' => $schema->array()->items($schema->string())->description('corr_ids to read; empty = most recent 20.'),
            'confirmation_ids' => $schema->array()->items($schema->string())->description('confirmation_ids from proposed actions.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $ids = $request->get('corr_ids');
        $query = AgentOutbound::query()->orderByDesc('created_at')->limit(20);
        if (is_array($ids) && $ids !== []) {
            $query->whereIn('corr_id', array_slice(array_filter($ids, 'is_string'), 0, 50));
        }

        $confirmations = $request->get('confirmation_ids');
        $byId = is_array($confirmations) ? array_slice(array_filter($confirmations, 'is_string'), 0, 50) : [];
        // a local capability that answered later is found by its corr_id on the confirmation row it ran from
        $byCorr = is_array($ids) ? array_slice(array_filter($ids, 'is_string'), 0, 50) : [];
        $proposed = $byId !== [] || $byCorr !== []
            ? AgentConfirmation::query()->where(fn ($q) => $q->whereIn('id', $byId)->orWhere(fn ($q) => $q->where('target', 'local')->whereIn('corr_id', $byCorr)))->get()
                ->map(fn (AgentConfirmation $row) => $this->confirmation($row))->values()->all()
            : [];

        $requests = $query->get()->map(fn (AgentOutbound $row) => $this->outbound($row))->values()->all();
        if (array_filter([...$requests, ...array_column($proposed, 'request')], fn ($r) => isset($r['answer'])) !== []) {
            $this->markTainted();
        }

        return $this->json(array_filter([
            'requests' => $requests,
            'confirmations' => $proposed,
        ], fn ($v) => $v !== []) + ['requests' => []]);
    }
}
