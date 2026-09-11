<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('ai_chat_messages', function (Blueprint $table) {
            // Log episodic tiap giliran chat (user + balasan asisten). Dibaca tool `recall`
            // dlabsos (daemons/ai-chat/mcp_tools.py) langsung dari SQLite untuk cari obrolan
            // lama lintas sesi. Bukan sumber kebenaran transcript CLI — ini indeks untuk recall.
            $table->id();
            $table->string('session_id');
            $table->string('role'); // 'user' | 'assistant'
            $table->text('content');
            $table->timestamps();

            $table->index(['session_id', 'created_at']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('ai_chat_messages');
    }
};
