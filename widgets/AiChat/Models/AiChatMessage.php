<?php

namespace App\Widgets\AiChat\Models;

use Illuminate\Database\Eloquent\Model;

class AiChatMessage extends Model
{
    protected $fillable = [
        'session_id',
        'role',
        'content',
    ];
}
