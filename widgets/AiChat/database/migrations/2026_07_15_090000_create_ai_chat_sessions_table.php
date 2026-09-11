<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('ai_chat_sessions', function (Blueprint $table) {
            // id = session id dari chatStore.js sisi frontend (bukan auto-increment),
            // supaya satu obrolan di riwayat lokal user tetap konsisten map ke satu
            // Claude session di server, biar --resume nyambung.
            $table->string('id')->primary();
            $table->uuid('claude_session_id');
            $table->boolean('started')->default(false);
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('ai_chat_sessions');
    }
};
