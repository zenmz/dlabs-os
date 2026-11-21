<?php

namespace App\Widgets\AiChat\Models;

use Illuminate\Database\Eloquent\Model;

class AiChatSession extends Model
{
    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'id',
        'claude_session_id',
        'started',
        'message_count',
        'total_cost_usd',
        'last_message_at',
    ];

    protected function casts(): array
    {
        return [
            'peer_data_at' => 'datetime',
            // {provider, ref} fixed at the first scoped send; app tools read it to stay inside that scope
            'scope' => 'array',
            'started' => 'boolean',
            'message_count' => 'integer',
            'total_cost_usd' => 'decimal:4',
            'last_message_at' => 'datetime',
        ];
    }
}
