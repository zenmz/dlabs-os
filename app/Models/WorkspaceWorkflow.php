<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\HasMany;

class WorkspaceWorkflow extends Model
{
    use HasFactory;

    protected $table = 'workspace_workflows';

    protected $fillable = [
        'uuid',
        'title',
        'description',
        'status',
        'current_step_index',
        'steps',
        'context',
        'created_by',
        'completed_at',
    ];

    protected $casts = [
        'current_step_index' => 'integer',
        'steps' => 'array',
        'context' => 'array',
        'completed_at' => 'datetime',
    ];

    public function tasks(): HasMany
    {
        return $this->hasMany(WorkspaceTask::class, 'workflow_id');
    }

    public function artifacts(): HasMany
    {
        return $this->hasMany(WorkspaceWorkflowArtifact::class, 'workflow_id');
    }

    public function currentStep(): ?array
    {
        $steps = $this->steps ?? [];
        $idx = $this->current_step_index;

        return $steps[$idx] ?? null;
    }

    public function totalSteps(): int
    {
        return count($this->steps ?? []);
    }

    public function isCompleted(): bool
    {
        return $this->status === 'completed';
    }

    public function isFailed(): bool
    {
        return $this->status === 'failed';
    }

    public function isActive(): bool
    {
        return $this->status === 'active';
    }
}
