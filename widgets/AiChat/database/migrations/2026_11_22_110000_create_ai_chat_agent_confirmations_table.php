<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('ai_chat_agent_confirmations', function (Blueprint $table) {
            $table->uuid('id')->primary();
            $table->string('kind', 16)->default('action');
            $table->string('target', 8);
            $table->string('peer', 64)->nullable();
            $table->string('capability', 128);
            $table->json('project_ref')->nullable();
            $table->json('args');
            $table->text('question')->nullable();
            $table->string('thread_id', 64)->nullable();
            $table->string('summary', 500);
            $table->string('status', 16)->default('pending')->index();
            $table->string('corr_id', 64)->nullable();
            $table->json('result')->nullable();
            $table->timestamp('decided_at')->nullable();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('ai_chat_agent_confirmations');
    }
};
