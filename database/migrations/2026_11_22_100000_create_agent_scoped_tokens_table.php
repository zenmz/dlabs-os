<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_scoped_tokens', function (Blueprint $table) {
            $table->string('token_hash', 64)->primary();
            $table->text('token');
            $table->string('session_key', 64)->index();
            $table->string('capability', 128);
            $table->string('sender', 64);
            $table->string('project_key', 64)->index();
            $table->json('project_ref');
            $table->string('thread_id', 64)->nullable();
            $table->string('repo_path', 1024)->nullable();
            $table->timestamp('expires_at');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_scoped_tokens');
    }
};
