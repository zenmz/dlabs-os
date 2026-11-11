<?php

namespace App\Services\Workflow;

use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use App\Models\WorkspaceWorkflowArtifact;
use App\Services\P2pService;
use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Str;

class WorkflowArtifactService
{
    public function __construct(
        private P2pService $p2p,
        private ?WorkspaceActivityLogger $logger = null,
    ) {}

    private function getLogger(): ?WorkspaceActivityLogger
    {
        if ($this->logger === null) {
            try {
                $this->logger = app(WorkspaceActivityLogger::class);
            } catch (\Throwable) {
                // Abaikan jika kontainer belum siap
            }
        }

        return $this->logger;
    }

    /**
     * Simpan konten mentah (teks/diff/markdown/json) langsung ke blob store beralamat sha256 kernel.
     */
    public function storeContent(
        string $name,
        string $content,
        ?WorkspaceWorkflow $workflow = null,
        ?string $stepId = null,
        ?WorkspaceTask $task = null,
        string $creatorType = 'agent',
        string $creatorName = 'AI Assistant',
        ?string $mimeType = null,
        array $metadata = []
    ): WorkspaceWorkflowArtifact {
        $hash = hash('sha256', $content);
        $sizeBytes = strlen($content);
        $targetPath = $this->p2p->blobPath($hash);

        if (! is_dir(dirname($targetPath))) {
            mkdir(dirname($targetPath), 0755, true);
        }

        if (! file_exists($targetPath)) {
            file_put_contents($targetPath, $content);
        }

        // Sematkan blob agar tidak dibersihkan otomatis oleh kernel housekeeper.
        $this->p2p->blobPin($hash, true);

        $resolvedMime = $mimeType ?: $this->detectMimeType($name, $content);

        $artifact = WorkspaceWorkflowArtifact::create([
            'uuid' => (string) Str::uuid(),
            'workflow_id' => $workflow?->id,
            'workflow_step_id' => $stepId,
            'task_id' => $task?->id,
            'name' => $name,
            'hash' => $hash,
            'mime_type' => $resolvedMime,
            'size_bytes' => $sizeBytes,
            'creator_type' => $creatorType,
            'creator_name' => $creatorName,
            'metadata' => $metadata,
        ]);

        $this->getLogger()?->logArtifact($artifact, $creatorName, "Artefak berkas '{$name}' dilampirkan.");

        return $artifact;
    }

    /**
     * Simpan file upload multipart dari browser pengguna ke blob store kernel.
     */
    public function storeUploadedFile(
        UploadedFile $file,
        ?WorkspaceWorkflow $workflow = null,
        ?string $stepId = null,
        ?WorkspaceTask $task = null,
        string $creatorType = 'user',
        string $creatorName = 'User',
        array $metadata = []
    ): WorkspaceWorkflowArtifact {
        $realPath = $file->getRealPath();
        $hash = hash_file('sha256', $realPath);
        $sizeBytes = $file->getSize();
        $targetPath = $this->p2p->blobPath($hash);

        if (! is_dir(dirname($targetPath))) {
            mkdir(dirname($targetPath), 0755, true);
        }

        if (! file_exists($targetPath)) {
            copy($realPath, $targetPath);
        }

        $this->p2p->blobPin($hash, true);

        $artifact = WorkspaceWorkflowArtifact::create([
            'uuid' => (string) Str::uuid(),
            'workflow_id' => $workflow?->id,
            'workflow_step_id' => $stepId,
            'task_id' => $task?->id,
            'name' => $file->getClientOriginalName(),
            'hash' => $hash,
            'mime_type' => $file->getClientMimeType() ?: 'application/octet-stream',
            'size_bytes' => $sizeBytes,
            'creator_type' => $creatorType,
            'creator_name' => $creatorName,
            'metadata' => $metadata,
        ]);

        $this->getLogger()?->logArtifact($artifact, $creatorName, "Berkas '{$artifact->name}' diunggah dan dilampirkan.");

        return $artifact;
    }

    /**
     * Baca konten utuh berkas dari blob store lokal.
     */
    public function readContent(WorkspaceWorkflowArtifact $artifact): ?string
    {
        $path = $this->p2p->blobPath($artifact->hash);
        if (! is_file($path)) {
            return null;
        }

        return (string) file_get_contents($path);
    }

    /**
     * Path absolut ke berkas blob di disk.
     */
    public function getBlobPath(WorkspaceWorkflowArtifact $artifact): string
    {
        return $this->p2p->blobPath($artifact->hash);
    }

    /**
     * Ringkasan pratinjau yang aman untuk ditampilkan pada antarmuka frontend.
     */
    public function previewArtifact(WorkspaceWorkflowArtifact $artifact, int $maxChars = 20000): array
    {
        $isText = $artifact->isTextual();
        $raw = $isText ? $this->readContent($artifact) : null;
        $totalChars = $raw !== null ? mb_strlen($raw) : 0;
        $truncated = $totalChars > $maxChars;
        $content = $truncated ? mb_substr((string) $raw, 0, $maxChars) : $raw;

        return [
            'uuid' => $artifact->uuid,
            'name' => $artifact->name,
            'hash' => $artifact->hash,
            'mime_type' => $artifact->mime_type,
            'size_bytes' => $artifact->size_bytes,
            'formatted_size' => $artifact->formattedSize(),
            'creator_type' => $artifact->creator_type,
            'creator_name' => $artifact->creator_name,
            'is_textual' => $isText,
            'is_diff' => $artifact->isDiff(),
            'is_markdown' => $artifact->isMarkdown(),
            'is_json' => $artifact->isJson(),
            'is_image' => $artifact->isImage(),
            'content' => $content,
            'truncated' => $truncated,
            'total_chars' => $totalChars,
            'created_at' => $artifact->created_at?->toISOString(),
        ];
    }

    private function detectMimeType(string $name, string $content): string
    {
        $ext = strtolower(pathinfo($name, PATHINFO_EXTENSION));

        return match ($ext) {
            'md', 'markdown' => 'text/markdown',
            'json' => 'application/json',
            'diff', 'patch' => 'text/x-diff',
            'js' => 'application/javascript',
            'ts' => 'text/typescript',
            'html' => 'text/html',
            'css' => 'text/css',
            'txt' => 'text/plain',
            'xml' => 'application/xml',
            'yml', 'yaml' => 'application/yaml',
            default => 'text/plain',
        };
    }
}
