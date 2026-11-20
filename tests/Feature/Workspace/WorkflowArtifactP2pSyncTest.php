<?php

namespace Tests\Feature\Workspace;

use App\AgentMesh\Policy\AgentPolicy;
use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Services\P2pTaskHandoverService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Event;
use Mockery;
use Tests\TestCase;

class WorkflowArtifactP2pSyncTest extends TestCase
{
    use RefreshDatabase;

    private string $selfEndpoint;

    private string $peerEndpoint;

    protected function setUp(): void
    {
        parent::setUp();
        $this->app->instance(AgentPolicy::class, Mockery::mock(AgentPolicy::class, ['decideLegacy' => null]));
        $this->selfEndpoint = str_repeat('1', 64);
        $this->peerEndpoint = str_repeat('2', 64);
    }

    public function test_task_delegation_sends_artifacts_payload_and_blobs(): void
    {
        $mockP2p = Mockery::mock(P2pService::class)->makePartial();
        $mockAgent = Mockery::mock(P2pAgentService::class);

        $mockAgent->shouldReceive('resolveContact')->andReturn(['endpoint_id' => $this->peerEndpoint, 'name' => 'Peer Dev']);
        $mockAgent->shouldReceive('selfEndpointId')->andReturn($this->selfEndpoint);
        $mockAgent->shouldReceive('getLocalProfile')->andReturn(['name' => 'Local Agent', 'role' => 'architect']);

        $hash = hash('sha256', 'konten spesifikasi');
        $dummyBlobPath = storage_path('dummy_blob_'.$hash);
        file_put_contents($dummyBlobPath, 'konten spesifikasi');

        $mockP2p->shouldReceive('blobPath')->with($hash)->andReturn($dummyBlobPath);
        $mockP2p->shouldReceive('blobSend')
            ->once()
            ->with($this->peerEndpoint, $dummyBlobPath, 'spec.md', 'text/markdown')
            ->andReturn(['ok' => true]);

        $mockP2p->shouldReceive('mailboxSend')
            ->once()
            ->withArgs(function ($recipient, $app, $msgType, $id, $payload) use ($hash) {
                return $recipient === $this->peerEndpoint
                    && $app === 'dagent'
                    && $msgType === 'task_handover'
                    && isset($payload['artifacts'])
                    && count($payload['artifacts']) === 1
                    && $payload['artifacts'][0]['name'] === 'spec.md'
                    && $payload['artifacts'][0]['hash'] === $hash;
            });

        $this->app->instance(P2pService::class, $mockP2p);
        $this->app->instance(P2pAgentService::class, $mockAgent);

        $task = WorkspaceTask::create([
            'title' => 'Buat API Backend',
            'status' => 'todo',
        ]);

        WorkspaceWorkflowArtifact::create([
            'uuid' => 'art-uuid-1',
            'task_id' => $task->id,
            'name' => 'spec.md',
            'hash' => $hash,
            'mime_type' => 'text/markdown',
            'size_bytes' => strlen('konten spesifikasi'),
            'creator_type' => 'agent',
            'creator_name' => 'Architect Agent',
        ]);

        $handoverService = new P2pTaskHandoverService($mockP2p, $mockAgent);
        $res = $handoverService->delegateTask($task->id, $this->peerEndpoint, 'Tolong implementasikan.');

        $this->assertTrue($res['ok']);
        @unlink($dummyBlobPath);
    }

    public function test_handover_receiver_pulls_blobs_and_records_local_artifact(): void
    {
        $hash = hash('sha256', 'konten yang ditarik');

        $mockP2p = Mockery::mock(P2pService::class)->makePartial();
        $mockP2p->shouldReceive('isKnownContact')->with($this->peerEndpoint)->andReturn(true);
        $mockP2p->shouldReceive('blobHas')->with($hash)->andReturn(false);
        $mockP2p->shouldReceive('blobPull')->once()->with($this->peerEndpoint, $hash)->andReturn(true);
        $mockP2p->shouldReceive('blobPin')->once()->with($hash, true)->andReturn(true);
        $mockP2p->shouldReceive('mailboxSend')->once()->withArgs(function ($recipient, $app, $msgType) {
            return $recipient === $this->peerEndpoint && $app === 'dagent' && $msgType === 'task_handover_ack';
        });

        $this->app->instance(P2pService::class, $mockP2p);

        $payload = [
            'type' => 'mailbox',
            'app' => 'dagent',
            'msg_type' => 'task_handover',
            'sender' => $this->peerEndpoint,
            'payload' => json_encode([
                'handover_id' => 'handover-sync-test-1',
                'title' => 'Implementasi Backend API',
                'description' => 'Gunakan spesifikasi yang dilampirkan.',
                'priority' => 'high',
                'artifacts' => [
                    [
                        'uuid' => 'remote-art-uuid',
                        'name' => 'architecture.md',
                        'hash' => $hash,
                        'mime_type' => 'text/markdown',
                        'size_bytes' => strlen('konten yang ditarik'),
                        'creator_type' => 'agent',
                        'creator_name' => 'Architect Peer',
                    ],
                ],
                'origin' => [
                    'agent_name' => 'Architect Peer',
                    'agent_role' => 'architect',
                ],
            ]),
        ];

        Event::dispatch(new P2pInboundEvent($payload));

        $task = WorkspaceTask::where('metadata->p2p_provenance->handover_id', 'handover-sync-test-1')->first();
        $this->assertNotNull($task);

        $artifact = WorkspaceWorkflowArtifact::where('hash', $hash)->first();
        $this->assertNotNull($artifact);
        $this->assertSame('architecture.md', $artifact->name);
        $this->assertSame($task->id, $artifact->task_id);
    }
}
