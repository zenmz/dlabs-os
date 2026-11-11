<?php

namespace Tests\Feature\Workspace;

use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\P2pService;
use App\Services\Workflow\WorkflowArtifactService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\File;
use Mockery;
use Tests\TestCase;

class WorkflowArtifactApiTest extends TestCase
{
    use RefreshDatabase;

    private string $tempBlobDir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->tempBlobDir = storage_path('testing_blobs_api_'.uniqid());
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

    public function test_api_store_and_list_artifacts_json_payload(): void
    {
        $workflow = WorkspaceWorkflow::create([
            'uuid' => 'wf-api-test-uuid',
            'title' => 'API Workflow Test',
            'status' => 'active',
            'current_step_index' => 0,
            'steps' => [
                ['step_id' => 'step_1_architect', 'role' => 'architect', 'title' => 'Arsitektur'],
            ],
        ]);

        // 1. Post artifact via JSON
        $postRes = $this->postJson("/api/workspace/workflows/{$workflow->uuid}/artifacts", [
            'name' => 'openapi.json',
            'content' => '{"openapi":"3.0.0","info":{"title":"DLabsOS API","version":"1.0"}}',
            'mime_type' => 'application/json',
            'step_id' => 'step_1_architect',
            'creator_name' => 'Backend Agent',
        ]);

        $postRes->assertCreated()
            ->assertJsonPath('ok', true)
            ->assertJsonPath('artifact.name', 'openapi.json')
            ->assertJsonPath('artifact.mime_type', 'application/json');

        $artifactUuid = $postRes->json('artifact.uuid');
        $this->assertNotNull($artifactUuid);

        // 2. List artifacts
        $listRes = $this->getJson("/api/workspace/workflows/{$workflow->uuid}/artifacts");
        $listRes->assertOk()
            ->assertJsonPath('ok', true)
            ->assertJsonCount(1, 'artifacts')
            ->assertJsonPath('artifacts.0.uuid', $artifactUuid)
            ->assertJsonPath('artifacts.0.is_json', true);

        // 3. Preview artifact
        $previewRes = $this->getJson("/api/workspace/artifacts/{$artifactUuid}/preview");
        $previewRes->assertOk()
            ->assertJsonPath('ok', true)
            ->assertJsonPath('preview.is_json', true)
            ->assertJsonPath('preview.content', '{"openapi":"3.0.0","info":{"title":"DLabsOS API","version":"1.0"}}');

        // 4. Download artifact
        $downloadRes = $this->get("/api/workspace/artifacts/{$artifactUuid}/download");
        $downloadRes->assertOk()
            ->assertHeader('Content-Disposition', 'attachment; filename=openapi.json');
    }

    public function test_api_store_multipart_file_upload(): void
    {
        $workflow = WorkspaceWorkflow::create([
            'uuid' => 'wf-file-upload-uuid',
            'title' => 'Upload Test',
            'status' => 'active',
            'current_step_index' => 0,
            'steps' => [],
        ]);

        $file = UploadedFile::fake()->createWithContent('system-arch.md', '# Arsitektur Sistem');

        $res = $this->post("/api/workspace/workflows/{$workflow->uuid}/artifacts", [
            'file' => $file,
            'creator_name' => 'Lead Architect',
        ], ['X-Requested-With' => 'XMLHttpRequest']);

        $res->assertCreated()
            ->assertJsonPath('ok', true)
            ->assertJsonPath('artifact.name', 'system-arch.md');

        $this->assertDatabaseHas('workspace_workflow_artifacts', [
            'workflow_id' => $workflow->id,
            'name' => 'system-arch.md',
        ]);
    }

    public function test_api_returns_404_for_unknown_workflow_or_artifact(): void
    {
        $this->getJson('/api/workspace/workflows/non-existent/artifacts')
            ->assertNotFound();

        $this->getJson('/api/workspace/artifacts/non-existent/preview')
            ->assertNotFound();

        $this->get('/api/workspace/artifacts/non-existent/download')
            ->assertNotFound();
    }
}
