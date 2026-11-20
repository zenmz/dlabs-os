<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_inbound', function (Blueprint $table) {
            $table->id();
            $table->string('sender', 64);
            $table->string('corr_id', 64);
            $table->string('kind', 16);
            $table->string('capability', 128);
            $table->string('project_key', 64)->index();
            $table->json('project_ref');
            $table->string('thread_id', 64)->nullable()->index();
            $table->unsignedInteger('turn')->nullable();
            $table->text('question')->nullable();
            $table->json('args');
            $table->string('args_hash', 64);
            $table->string('repo_path', 1024)->nullable();
            $table->string('state', 32)->index();
            $table->string('reason', 32)->nullable();
            $table->json('reply')->nullable();
            $table->timestamp('reply_sent_at')->nullable();
            $table->unsignedInteger('attempts')->default(0);
            $table->timestamp('waiting_since')->nullable();
            $table->timestamp('deadline_at')->nullable();
            $table->timestamps();
            $table->unique(['sender', 'corr_id']);
        });

        Schema::create('agent_approvals', function (Blueprint $table) {
            $table->string('token', 64)->primary();
            $table->string('sender', 64);
            $table->string('corr_id', 64);
            $table->string('capability', 128);
            $table->string('args_hash', 64);
            $table->timestamp('expires_at');
            $table->timestamp('used_at')->nullable();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_approvals');
        Schema::dropIfExists('agent_inbound');
    }
};
