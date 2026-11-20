<?php

namespace Tests\Feature;

use App\AgentMesh\Policy\AgentPolicy;
use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Services\P2pTaskHandoverService;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\TestCase;

class P2pWorkflowHandoverTest extends TestCase
{
    use RefreshDatabase;

    private string $selfEndpoint;

    private string $peerEndpoint;

    protected function setUp(): void
    {
        parent::setUp();
        $this->app->instance(AgentPolicy::class, Mockery::mock(AgentPolicy::class, ['decideLegacy' => null]));
        $this->selfEndpoint = str_repeat('a', 64);
        $this->peerEndpoint = str_repeat('b', 64);
    }

    public function test_workflow_step_delegation_sends_workflow_metadata(): void
    {
        $mockP2p = Mockery::mock(P2pService::class);
        $mockAgent = Mockery::mock(P2pAgentService::class);

        $mockAgent->shouldReceive('resolveContact')
            ->with($this->peerEndpoint)
            ->andReturn(['endpoint_id' => $this->peerEndpoint, 'name' => 'Bob Architect']);

        $mockAgent->shouldReceive('selfEndpointId')->andReturn($this->selfEndpoint);
        $mockAgent->shouldReceive('getLocalProfile')->andReturn([
            'name' => 'Alice Coordinator',
            'role' => 'coordinator',
        ]);

        $mockP2p->shouldReceive('mailboxSend')
            ->once()
            ->withArgs(function ($recipient, $app, $msgType, $id, $payload) {
                return $recipient === $this->peerEndpoint
                    && $app === 'dagent'
                    && $msgType === 'task_handover'
                    && isset($payload['workflow'])
                    && $payload['workflow']['role'] === 'architect'
                    && $payload['workflow']['total_steps'] === 4;
            });

        $this->app->instance(P2pService::class, $mockP2p);
        $this->app->instance(P2pAgentService::class, $mockAgent);

        $stateMachine = new WorkflowStateMachine;
        $workflow = $stateMachine->createWorkflow('Proyek Multi-Agent');

        $handoverService = new P2pTaskHandoverService($mockP2p, $mockAgent);
        $result = $handoverService->delegateWorkflowStep($workflow, $this->peerEndpoint, 'Susun arsitektur P2P');

        $this->assertTrue($result['ok']);
        $workflow->refresh();
        $this->assertSame($this->peerEndpoint, $workflow->steps[0]['assignee_peer_id']);
    }

    public function test_receiver_stores_workflow_metadata_on_task(): void
    {
        $mockP2p = Mockery::mock(P2pService::class);
        $mockP2p->shouldReceive('isKnownContact')->with($this->peerEndpoint)->andReturn(true);
        $mockP2p->shouldReceive('mailboxSend')->once()->with(
            $this->peerEndpoint,
            'dagent',
            'task_handover_ack',
            Mockery::type('string'),
            Mockery::type('array')
        );
        $this->app->instance(P2pService::class, $mockP2p);

        $event = new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => 'dagent',
            'msg_type' => 'task_handover',
            'sender' => $this->peerEndpoint,
            'payload' => json_encode([
                'handover_id' => 'handover-1234',
                'title' => 'Rancang Schema Database',
                'instructions' => 'Fokus pada SQLite dan performa query',
                'workflow' => [
                    'workflow_uuid' => 'wf-5555',
                    'step_id' => 'step_1',
                    'step_index' => 0,
                    'total_steps' => 4,
                    'role' => 'architect',
                ],
                'origin' => [
                    'agent_name' => 'Alice Coordinator',
                    'agent_role' => 'coordinator',
                    'timestamp' => now()->toISOString(),
                ],
            ]),
        ]);

        event($event);

        $task = WorkspaceTask::where('metadata->p2p_provenance->handover_id', 'handover-1234')->first();
        $this->assertNotNull($task);
        $this->assertStringContainsString('[Handover: architect]', $task->title);
        $this->assertContains('workflow', $task->tags);
        $this->assertContains('architect', $task->tags);
        $this->assertSame('wf-5555', $task->metadata['p2p_provenance']['workflow']['workflow_uuid']);
    }

    public function test_step_completed_notification_advances_coordinator_workflow(): void
    {
        $stateMachine = new WorkflowStateMachine;
        $workflow = $stateMachine->createWorkflow('Workflow Estafet');
        $handoverId = 'handover-estafet-001';

        $task = WorkspaceTask::create([
            'workflow_id' => $workflow->id,
            'workflow_step_id' => $workflow->steps[0]['step_id'],
            'title' => 'Langkah Arsitektur',
            'status' => 'in_progress',
            'metadata' => [
                'p2p_delegated' => [
                    'handover_id' => $handoverId,
                    'recipient_endpoint_id' => $this->peerEndpoint,
                    'status' => 'dispatched',
                ],
            ],
        ]);

        $mockP2p = Mockery::mock(P2pService::class);
        $mockAgent = Mockery::mock(P2pAgentService::class);
        $mockAgent->shouldReceive('listPeerAgents')->andReturn([]);
        $mockAgent->shouldReceive('selfEndpointId')->andReturn($this->selfEndpoint);

        $this->app->instance(P2pService::class, $mockP2p);
        $this->app->instance(P2pAgentService::class, $mockAgent);

        $event = new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => 'dagent',
            'msg_type' => 'task_step_completed',
            'sender' => $this->peerEndpoint,
            'payload' => json_encode([
                'handover_id' => $handoverId,
                'workflow_uuid' => $workflow->uuid,
                'step_id' => $workflow->steps[0]['step_id'],
                'step_index' => 0,
                'role' => 'architect',
                'result' => [
                    'spec_file' => 'docs/spec-auth.md',
                    'summary' => 'Spesifikasi telah disetujui',
                ],
                'completed_at' => now()->toISOString(),
            ]),
        ]);

        event($event);

        $task->refresh();
        $this->assertSame('done', $task->status);
        $this->assertSame('completed', $task->metadata['p2p_delegated']['status']);

        $workflow->refresh();
        $this->assertSame(1, $workflow->current_step_index);
        $this->assertSame('backend', $workflow->steps[1]['role']);

        // no matching peer is online, so a local task is created for the backend step
        $nextLocalTask = WorkspaceTask::where('workflow_id', $workflow->id)
            ->where('workflow_step_id', $workflow->steps[1]['step_id'])
            ->first();
        $this->assertNotNull($nextLocalTask);
        $this->assertSame('todo', $nextLocalTask->status);
    }
}
