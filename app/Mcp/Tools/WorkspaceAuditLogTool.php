<?php

namespace App\Mcp\Tools;

use App\Models\WorkspaceActivity;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

#[IsReadOnly]
class WorkspaceAuditLogTool extends Tool
{
    protected string $name = 'workspace.audit_log';

    protected string $description = 'Reads the activity history and audit trail of workflows, task delegation, and multi-agent interactions.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'entity_type' => $schema->string()->description('Optional entity type filter ("workflow", "task", "artifact", "p2p")'),
            'entity_uuid' => $schema->string()->description('Optional filter by the UUID of a specific workflow, task, or artifact'),
            'actor_type' => $schema->string()->description('Optional actor type filter ("agent", "user", "system")'),
            'severity' => $schema->string()->description('Optional severity filter ("info", "notice", "warning", "error", "success")'),
            'limit' => $schema->integer()->description('Maximum number of entries returned (default: 25, max: 100)'),
        ];
    }

    public function handle(Request $request): Response
    {
        $query = WorkspaceActivity::query()->latest('id');

        if ($request->has('entity_type') && $request->get('entity_type')) {
            $query->where('entity_type', $request->get('entity_type'));
        }

        if ($request->has('entity_uuid') && $request->get('entity_uuid')) {
            $query->where('entity_uuid', $request->get('entity_uuid'));
        }

        if ($request->has('actor_type') && $request->get('actor_type')) {
            $query->where('actor_type', $request->get('actor_type'));
        }

        if ($request->has('severity') && $request->get('severity')) {
            $query->where('severity', $request->get('severity'));
        }

        $limit = min((int) ($request->get('limit') ?: 25), 100);
        $records = $query->limit($limit)->get();

        $timelineLines = [];
        $activities = [];

        foreach ($records as $a) {
            $icon = $a->icon();
            $time = $a->created_at?->format('Y-m-d H:i:s') ?? '-';
            $timelineLines[] = "{$time} {$icon} [{$a->actor_name}] {$a->summary} (Status: {$a->severity})";

            $activities[] = [
                'uuid' => $a->uuid,
                'activity_type' => $a->activity_type,
                'entity_type' => $a->entity_type,
                'entity_uuid' => $a->entity_uuid,
                'actor_type' => $a->actor_type,
                'actor_name' => $a->actor_name,
                'summary' => $a->summary,
                'severity' => $a->severity,
                'created_at' => $a->created_at?->toISOString(),
            ];
        }

        return Response::json([
            'ok' => true,
            'total_retrieved' => count($activities),
            'timeline_text' => implode("\n", $timelineLines),
            'activities' => $activities,
        ]);
    }
}
