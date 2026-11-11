<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

class WorkspaceWorkflowArtifact extends Model
{
    use HasFactory;

    protected $table = 'workspace_workflow_artifacts';

    protected $fillable = [
        'uuid',
        'workflow_id',
        'workflow_step_id',
        'task_id',
        'name',
        'hash',
        'mime_type',
        'size_bytes',
        'creator_type',
        'creator_name',
        'metadata',
    ];

    protected $casts = [
        'size_bytes' => 'integer',
        'metadata' => 'array',
    ];

    public function workflow(): BelongsTo
    {
        return $this->belongsTo(WorkspaceWorkflow::class, 'workflow_id');
    }

    public function task(): BelongsTo
    {
        return $this->belongsTo(WorkspaceTask::class, 'task_id');
    }

    public function isTextual(): bool
    {
        $mime = strtolower($this->mime_type ?? '');
        if (str_starts_with($mime, 'text/')) {
            return true;
        }

        if (in_array($mime, [
            'application/json',
            'application/xml',
            'application/javascript',
            'application/x-yaml',
            'application/yaml',
        ], true)) {
            return true;
        }

        $ext = strtolower(pathinfo($this->name, PATHINFO_EXTENSION));

        return in_array($ext, [
            'md', 'txt', 'diff', 'patch', 'json', 'yaml', 'yml',
            'js', 'ts', 'svelte', 'php', 'rs', 'py', 'sh', 'css', 'html',
        ], true);
    }

    public function isDiff(): bool
    {
        $mime = strtolower($this->mime_type ?? '');
        $ext = strtolower(pathinfo($this->name, PATHINFO_EXTENSION));

        return str_contains($mime, 'diff') || in_array($ext, ['diff', 'patch'], true);
    }

    public function isMarkdown(): bool
    {
        $mime = strtolower($this->mime_type ?? '');
        $ext = strtolower(pathinfo($this->name, PATHINFO_EXTENSION));

        return str_contains($mime, 'markdown') || $ext === 'md';
    }

    public function isJson(): bool
    {
        $mime = strtolower($this->mime_type ?? '');
        $ext = strtolower(pathinfo($this->name, PATHINFO_EXTENSION));

        return str_contains($mime, 'json') || $ext === 'json';
    }

    public function isImage(): bool
    {
        return str_starts_with(strtolower($this->mime_type ?? ''), 'image/');
    }

    public function formattedSize(): string
    {
        $bytes = (int) $this->size_bytes;
        if ($bytes < 1024) {
            return "{$bytes} B";
        }
        if ($bytes < 1048576) {
            return round($bytes / 1024, 1).' KB';
        }

        return round($bytes / 1048576, 2).' MB';
    }
}
