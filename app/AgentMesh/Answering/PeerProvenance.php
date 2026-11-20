<?php

namespace App\AgentMesh\Answering;

use App\AgentMesh\Policy\Defaults;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;

/**
 * Tasks and workflows the assistant writes while its chat holds member data carry that text on; they are stamped
 * so any later chat that reads them is marked too. Only MCP requests stamp: other callers carry no assistant session.
 */
final class PeerProvenance
{
    public const KEY = 'p2p_peer_data';

    public static function register(): void
    {
        WorkspaceTask::saving(function (WorkspaceTask $task) {
            if (self::writingWithPeerData()) {
                $task->metadata = [self::KEY => true] + (array) ($task->metadata ?? []);
            }
        });
        WorkspaceWorkflow::saving(function (WorkspaceWorkflow $workflow) {
            if (self::writingWithPeerData()) {
                $workflow->context = [self::KEY => true] + (array) ($workflow->context ?? []);
            }
        });
        // an artifact is read through its workflow, so the workflow carries the stamp
        WorkspaceWorkflowArtifact::created(function (WorkspaceWorkflowArtifact $artifact) {
            $workflow = self::writingWithPeerData() ? WorkspaceWorkflow::find($artifact->workflow_id) : null;
            $workflow?->save();
        });
    }

    /** Marks the reading chat when any of the given tasks or workflows came from peers or from a marked chat. */
    public static function markIfCarried(iterable $models): void
    {
        foreach ($models as $model) {
            if ($model !== null && self::carries($model)) {
                Defaults::taint()->markTainted();

                return;
            }
        }
    }

    public static function carries(WorkspaceTask|WorkspaceWorkflow $model): bool
    {
        if ($model instanceof WorkspaceWorkflow) {
            return isset(((array) $model->context)[self::KEY]);
        }
        $meta = (array) $model->metadata;

        return isset($meta[self::KEY]) || isset($meta['p2p_task_ref']) || isset($meta['p2p_provenance']) || isset($meta['p2p_shared_board']);
    }

    private static function writingWithPeerData(): bool
    {
        return app()->bound('request') && request()->is('mcp/*') && Defaults::taint()->tainted();
    }
}
