<?php

namespace Tests\Feature\Workspace;

use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\P2pService;
use App\Services\Workflow\WorkflowArtifactService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\File;
use Mockery;
use Tests\TestCase;

class WorkflowArtifactStorageTest extends TestCase
{
    use RefreshDatabase;

    private string $tempBlobDir;

    protected function setUp(): void
    {
        parent::setUp();

        $this->tempBlobDir = storage_path('testing_blobs_'.uniqid());
        config(['p2p.blob_dir' => $this->tempBlobDir]);
        if (! is_dir($this->tempBlobDir)) {
            mkdir($this->tempBlobDir, 0755, true);
        }
    }

    protected function tearDown(): void
    {
        if (is_dir($this->tempBlobDir)) {
            File::deleteDirectory($this->tempBlobDir);
        }
        parent::tearDown();
    }

    public function test_store_content_creates_artifact_and_pins_blob(): void
    {
        $p2pMock = Mockery::mock(P2pService::class)->makePartial();
        $p2pMock->shouldReceive('blobPin')
            ->once()
            ->with(Mockery::type('string'), true)
            ->andReturn(true);

        $this->app->instance(P2pService::class, $p2pMock);

        $workflow = WorkspaceWorkflow::create([
            'uuid' => 'wf-test-uuid',
            'title' => 'Test Workflow',
            'status' => 'active',
            'current_step_index' => 0,
            'steps' => [
                ['step_id' => 'step_1_architect', 'role' => 'architect', 'title' => 'Arsitektur'],
            ],
        ]);

        $task = WorkspaceTask::create([
            'workflow_id' => $workflow->id,
            'workflow_step_id' => 'step_1_architect',
            'title' => 'Desain Arsitektur',
        ]);

        $service = $this->app->make(WorkflowArtifactService::class);
        $content = "# Spesifikasi Teknis DLabsOS\n\nDesain arsitektur P2P multi-agen.";

        $artifact = $service->storeContent(
            name: 'architecture-spec.md',
            content: $content,
            workflow: $workflow,
            stepId: 'step_1_architect',
            task: $task,
            creatorType: 'agent',
            creatorName: 'Architect Agent'
        );

        $this->assertInstanceOf(WorkspaceWorkflowArtifact::class, $artifact);
        $this->assertSame('architecture-spec.md', $artifact->name);
        $this->assertSame(hash('sha256', $content), $artifact->hash);
        $this->assertSame('text/markdown', $artifact->mime_type);
        $this->assertSame(strlen($content), $artifact->size_bytes);
        $this->assertTrue($artifact->isTextual());
        $this->assertTrue($artifact->isMarkdown());
        $this->assertFalse($artifact->isDiff());

        // Ensure the file is really stored in the blob dir
        $expectedPath = $this->tempBlobDir.'/'.$artifact->hash;
        $this->assertFileExists($expectedPath);
        $this->assertSame($content, file_get_contents($expectedPath));

        // Verify content reading and relations
        $this->assertSame($content, $service->readContent($artifact));
        $this->assertSame($workflow->id, $artifact->workflow->id);
        $this->assertSame($task->id, $artifact->task->id);
        $this->assertCount(1, $workflow->artifacts);
        $this->assertCount(1, $task->artifacts);

        // Preview helper
        $preview = $service->previewArtifact($artifact);
        $this->assertTrue($preview['is_markdown']);
        $this->assertSame($content, $preview['content']);
        $this->assertFalse($preview['truncated']);
    }

    public function test_store_uploaded_file(): void
    {
        $p2pMock = Mockery::mock(P2pService::class)->makePartial();
        $p2pMock->shouldReceive('blobPin')
            ->once()
            ->with(Mockery::type('string'), true)
            ->andReturn(true);

        $this->app->instance(P2pService::class, $p2pMock);

        $file = UploadedFile::fake()->createWithContent('patch.diff', "--- a/app.js\n+++ b/app.js\n@@ -1 +1 @@\n-old\n+new");

        $service = $this->app->make(WorkflowArtifactService::class);
        $artifact = $service->storeUploadedFile($file);

        $this->assertSame('patch.diff', $artifact->name);
        $this->assertTrue($artifact->isDiff());
        $this->assertTrue($artifact->isTextual());
        $this->assertDatabaseHas('workspace_workflow_artifacts', [
            'id' => $artifact->id,
            'name' => 'patch.diff',
            'hash' => $artifact->hash,
        ]);
    }
}
