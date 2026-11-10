<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Database\Eloquent\Model;

class WorkspaceTask extends Model
{
    use HasFactory;

    protected $table = 'workspace_tasks';

    protected $fillable = [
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
        'due_date' => 'date',
        'tags' => 'array',
        'metadata' => 'array',
        'completed_at' => 'datetime',
    ];
}
