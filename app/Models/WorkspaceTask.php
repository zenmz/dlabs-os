<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;
use Illuminate\Support\Str;

class WorkspaceTask extends Model
{
    use HasFactory;

    protected $table = 'workspace_tasks';

    protected $fillable = [
        'uuid',
        'workflow_id',
        'workflow_step_id',
        'title',
        'description',
        'status',
        'priority',
        'due_date',
        'tags',
        'metadata',
        'completed_at',
    ];

    protected $casts = [
        'workflow_id' => 'integer',
        'due_date' => 'date',
        'tags' => 'array',
        'metadata' => 'array',
        'completed_at' => 'datetime',
    ];

    protected static function booted(): void
    {
        static::creating(function (WorkspaceTask $task) {
            if (empty($task->uuid)) {
                $task->uuid = (string) Str::uuid();
            }
        });
    }

    public function workflow(): BelongsTo
    {
        return $this->belongsTo(WorkspaceWorkflow::class, 'workflow_id');
    }

    public function artifacts(): HasMany
    {
        return $this->hasMany(WorkspaceWorkflowArtifact::class, 'task_id');
    }
}
