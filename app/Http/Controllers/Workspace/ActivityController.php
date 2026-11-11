<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\WorkspaceActivity;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class ActivityController extends Controller
{
    /**
     * Mengambil riwayat aktivitas & audit trail terpadu desktop dengan filter dan metrik agregasi.
     */
    public function index(Request $request): JsonResponse
    {
        $query = WorkspaceActivity::query()->latest('id');

        if ($request->filled('entity_type')) {
            $query->where('entity_type', $request->query('entity_type'));
        }

        if ($request->filled('entity_uuid')) {
            $query->where('entity_uuid', $request->query('entity_uuid'));
        }

        if ($request->filled('activity_type')) {
            $query->where('activity_type', $request->query('activity_type'));
        }

        if ($request->filled('actor_type')) {
            $query->where('actor_type', $request->query('actor_type'));
        }

        if ($request->filled('severity')) {
            $query->where('severity', $request->query('severity'));
        }

        if ($request->filled('since')) {
            $query->where('created_at', '>=', $request->query('since'));
        }

        $limit = min((int) ($request->query('limit', 50)), 200);
        $activities = $query->limit($limit)->get()->map(function (WorkspaceActivity $a) {
            return [
                'id' => $a->id,
                'uuid' => $a->uuid,
                'activity_type' => $a->activity_type,
                'entity_type' => $a->entity_type,
                'entity_id' => $a->entity_id,
                'entity_uuid' => $a->entity_uuid,
                'actor_type' => $a->actor_type,
                'actor_name' => $a->actor_name,
                'actor_endpoint_id' => $a->actor_endpoint_id,
                'summary' => $a->summary,
                'details' => $a->details,
                'severity' => $a->severity,
                'timeline_variant' => $a->timelineVariant(),
                'icon' => $a->icon(),
                'time_ago' => $a->created_at?->diffForHumans(),
                'created_at' => $a->created_at?->toISOString(),
            ];
        });

        $summary = [
            'total' => WorkspaceActivity::count(),
            'by_actor' => [
                'agent' => WorkspaceActivity::where('actor_type', 'agent')->count(),
                'user' => WorkspaceActivity::where('actor_type', 'user')->count(),
                'system' => WorkspaceActivity::where('actor_type', 'system')->count(),
            ],
            'by_entity' => [
                'workflow' => WorkspaceActivity::where('entity_type', 'workflow')->count(),
                'task' => WorkspaceActivity::where('entity_type', 'task')->count(),
                'artifact' => WorkspaceActivity::where('entity_type', 'artifact')->count(),
                'p2p' => WorkspaceActivity::where('entity_type', 'p2p')->count(),
            ],
            'by_severity' => [
                'info' => WorkspaceActivity::where('severity', 'info')->count(),
                'success' => WorkspaceActivity::where('severity', 'success')->count(),
                'warning' => WorkspaceActivity::where('severity', 'warning')->count(),
                'error' => WorkspaceActivity::where('severity', 'error')->count(),
            ],
        ];

        return response()->json([
            'ok' => true,
            'summary' => $summary,
            'activities' => $activities,
        ]);
    }

    public function show(string $uuid): JsonResponse
    {
        $activity = WorkspaceActivity::where('uuid', $uuid)->first();
        if (! $activity) {
            return response()->json(['ok' => false, 'error' => 'Aktivitas tidak ditemukan.'], 404);
        }

        return response()->json([
            'ok' => true,
            'activity' => [
                'id' => $activity->id,
                'uuid' => $activity->uuid,
                'activity_type' => $activity->activity_type,
                'entity_type' => $activity->entity_type,
                'entity_id' => $activity->entity_id,
                'entity_uuid' => $activity->entity_uuid,
                'actor_type' => $activity->actor_type,
                'actor_name' => $activity->actor_name,
                'actor_endpoint_id' => $activity->actor_endpoint_id,
                'summary' => $activity->summary,
                'details' => $activity->details,
                'severity' => $activity->severity,
                'timeline_variant' => $activity->timelineVariant(),
                'icon' => $activity->icon(),
                'time_ago' => $activity->created_at?->diffForHumans(),
                'created_at' => $activity->created_at?->toISOString(),
            ],
        ]);
    }
}
