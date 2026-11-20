<?php

namespace Tests\Feature\Mcp;

use App\Mcp\Tools\WorkflowAttachArtifactTool;
use App\Mcp\Tools\WorkflowGetArtifactTool;
use App\Mcp\Tools\WorkflowListArtifactsTool;
use App\Models\WorkspaceWorkflow;
use App\Services\P2pService;
use App\Services\Workflow\WorkflowArtifactService;
use App\Support\McpToolRegistry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\File;
use Laravel\Mcp\Request;
use Mockery;
use Tests\TestCase;

class WorkflowArtifactToolsTest extends TestCase
{
    use RefreshDatabase;

    private string $tempBlobDir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->tempBlobDir = storage_path('testing_mcp_blobs_'.uniqid());
        config(['p2p.blob_dir' => $this->tempBlobDir]);
        if (! is_dir($this->tempBlobDir)) {
            mkdir($this->tempBlobDir, 0755, true);
        }

        $p2pMock = Mockery::mock(P2pService::class)->makePartial();
        $p2pMock->shouldReceive('blobPin')->andReturn(true);
        $this->app->instance(P2pService::class, $p2pMock);
    }

    protected function tearDown(): void
    {
        if (is_dir($this->tempBlobDir)) {
            File::deleteDirectory($this->tempBlobDir);
        }
        parent::tearDown();
    }

    public function test_tools_are_registered_in_core_mcp_registry(): void
    {
        $registry = $this->app->make(McpToolRegistry::class);
        $classes = $registry->toolClasses();

        $this->assertContains(WorkflowAttachArtifactTool::class, $classes);
        $this->assertContains(WorkflowGetArtifactTool::class, $classes);
        $this->assertContains(WorkflowListArtifactsTool::class, $classes);
    }

    public function test_mcp_workflow_artifacts_lifecycle(): void
    {
        $workflow = WorkspaceWorkflow::create([
            'uuid' => 'wf-mcp-test-uuid',
            'title' => 'Workflow MCP Test',
            'status' => 'active',
            'current_step_index' => 0,
            'steps' => [
                ['step_id' => 'step_1_architect', 'role' => 'architect', 'title' => 'Arsitektur'],
            ],
        ]);

        $attachTool = $this->app->make(WorkflowAttachArtifactTool::class);
        $artifactService = $this->app->make(WorkflowArtifactService::class);

        // 1. Attach artifact
        $reqAttach = new Request([
            'workflow_uuid' => $workflow->uuid,
            'name' => 'system-design.md',
            'content' => "# System Design\n\nP2P Multi-Agent Architecture.",
            'creator_name' => 'Architect AI',
        ]);

        $resAttach = $attachTool->handle($reqAttach, $artifactService);
        $dataAttach = json_decode($resAttach->content(), true);

        $this->assertTrue($dataAttach['ok']);
        $artifactUuid = $dataAttach['artifact']['uuid'];
        $this->assertNotNull($artifactUuid);

        // 2. List artifacts
        $listTool = $this->app->make(WorkflowListArtifactsTool::class);
        $reqList = new Request(['workflow_uuid' => $workflow->uuid]);
        $resList = $listTool->handle($reqList);
        $dataList = json_decode($resList->content(), true);

        $this->assertTrue($dataList['ok']);
        $this->assertSame(1, $dataList['total_artifacts']);
        $this->assertSame('system-design.md', $dataList['artifacts'][0]['name']);

        // 3. Get artifact
        $getTool = $this->app->make(WorkflowGetArtifactTool::class);
        $reqGet = new Request(['artifact_uuid' => $artifactUuid]);
        $resGet = $getTool->handle($reqGet, $artifactService);
        $dataGet = json_decode($resGet->content(), true);

        $this->assertTrue($dataGet['ok']);
        $this->assertSame('system-design.md', $dataGet['artifact']['name']);
        $this->assertStringContainsString('P2P Multi-Agent Architecture', $dataGet['artifact']['content']);
    }
}
