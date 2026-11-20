<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_task_inbox', function (Blueprint $table) {
            $table->id();
            $table->string('task_ref', 128);
            $table->string('project_key', 64)->index();
            $table->json('project_ref');
            $table->string('assigner', 64)->index();
            $table->string('assigner_name', 120)->default('');
            $table->string('kind', 16);
            $table->string('title', 255);
            $table->text('description')->nullable();
            $table->string('due', 32)->nullable();
            $table->string('repo_hint', 512)->nullable();
            $table->string('handler', 64);
            $table->string('local_ref', 128)->nullable();
            $table->string('state', 16)->index();
            $table->string('reject_reason', 32)->nullable();
            $table->json('seq_in');
            $table->unsignedInteger('seq_out')->default(0);
            $table->json('pending_handover')->nullable();
            $table->timestamps();
            $table->unique(['project_key', 'task_ref']);
        });

        Schema::create('agent_task_outbox', function (Blueprint $table) {
            $table->id();
            $table->string('task_ref', 128);
            $table->string('assignee', 64);
            $table->string('project_key', 64)->index();
            $table->json('project_ref')->nullable();
            $table->string('state', 16);
            $table->string('status', 16)->nullable();
            $table->unsignedInteger('progress')->nullable();
            $table->text('note')->nullable();
            $table->string('reason', 32)->nullable();
            $table->string('accepted_by_app', 64)->nullable();
            $table->unsignedInteger('seq_in')->default(0);
            $table->unsignedInteger('seq_out')->default(0);
            $table->timestamps();
            $table->unique(['task_ref', 'assignee']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_task_outbox');
        Schema::dropIfExists('agent_task_inbox');
    }
};
