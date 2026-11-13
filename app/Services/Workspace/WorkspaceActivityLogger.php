<?php

namespace App\Services\Workspace;

use App\Models\WorkspaceActivity;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;

class WorkspaceActivityLogger
{
    /**
     * Catat satu kejadian audit trail terstruktur ke database core.
     */
    public function log(
        string $activityType,
        string $entityType,
        ?int $entityId,
        ?string $entityUuid,
        string $actorType,
        string $actorName,
        string $summary,
        array $details = [],
        string $severity = 'info',
        ?string $actorEndpointId = null
    ): WorkspaceActivity {
        return WorkspaceActivity::create([
            'activity_type' => $activityType,
            'entity_type' => $entityType,
            'entity_id' => $entityId,
            'entity_uuid' => $entityUuid,
            'actor_type' => $actorType,
            'actor_name' => $actorName,
            'actor_endpoint_id' => $actorEndpointId,
            'summary' => $summary,
            'details' => $details,
            'severity' => $severity,
        ]);
    }

    public function logWorkflow(
        string $type,
        WorkspaceWorkflow $workflow,
        string $actorType,
        string $actorName,
        string $summary,
        array $details = [],
        string $severity = 'info'
    ): WorkspaceActivity {
        return $this->log(
            activityType: $type,
            entityType: 'workflow',
            entityId: $workflow->id,
            entityUuid: $workflow->uuid,
            actorType: $actorType,
            actorName: $actorName,
            summary: $summary,
            details: array_merge([
                'workflow_title' => $workflow->title,
                'current_step_index' => $workflow->current_step_index,
                'total_steps' => $workflow->totalSteps(),
                'status' => $workflow->status,
            ], $details),
            severity: $severity
        );
    }

    public function logTask(
        string $type,
        WorkspaceTask $task,
        string $actorType,
        string $actorName,
        string $summary,
        array $details = [],
        string $severity = 'info'
    ): WorkspaceActivity {
        return $this->log(
            activityType: $type,
            entityType: 'task',
            entityId: $task->id,
            entityUuid: $task->uuid,
            actorType: $actorType,
            actorName: $actorName,
            summary: $summary,
            details: array_merge([
                'task_title' => $task->title,
                'status' => $task->status,
                'priority' => $task->priority,
                'workflow_id' => $task->workflow_id,
            ], $details),
            severity: $severity
        );
    }

    public function logArtifact(
        WorkspaceWorkflowArtifact $artifact,
        string $actorName,
        string $summary,
        array $details = []
    ): WorkspaceActivity {
        return $this->log(
            activityType: 'artifact_attached',
            entityType: 'artifact',
            entityId: $artifact->id,
            entityUuid: $artifact->uuid,
            actorType: $artifact->creator_type,
            actorName: $actorName,
            summary: $summary,
            details: array_merge([
                'artifact_name' => $artifact->name,
                'hash' => $artifact->hash,
                'mime_type' => $artifact->mime_type,
                'size_bytes' => $artifact->size_bytes,
                'workflow_id' => $artifact->workflow_id,
                'workflow_step_id' => $artifact->workflow_step_id,
            ], $details),
            severity: 'info'
        );
    }

    public function logP2pHandover(
        string $action,
        string $handoverId,
        string $sender,
        string $receiver,
        string $summary,
        array $details = []
    ): WorkspaceActivity {
        return $this->log(
            activityType: 'p2p_handover_'.$action,
            entityType: 'p2p',
            entityId: null,
            entityUuid: $handoverId,
            actorType: 'agent',
            actorName: substr($sender, 0, 12),
            summary: $summary,
            details: array_merge([
                'handover_id' => $handoverId,
                'sender' => $sender,
                'receiver' => $receiver,
            ], $details),
            severity: 'info',
            actorEndpointId: $sender
        );
    }

    /** Catat aktivitas ephemeral pairing & trust exchange P2P ke jejak audit workspace. */
    public function logP2pPairing(
        string $action,
        string $token,
        string $summary,
        array $details = [],
        string $severity = 'info',
        ?string $peerEndpointId = null
    ): WorkspaceActivity {
        return $this->log(
            activityType: 'p2p_pairing_'.$action,
            entityType: 'p2p_pairing',
            entityId: null,
            entityUuid: $token,
            actorType: 'user',
            actorName: 'workspace_user',
            summary: $summary,
            details: array_merge(['token' => $token], $details),
            severity: $severity,
            actorEndpointId: $peerEndpointId
        );
    }
}
