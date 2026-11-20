<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_audit_log', function (Blueprint $table) {
            $table->id();
            $table->timestamp('at')->index();
            $table->string('sender', 64)->index();
            $table->string('project_key', 64)->nullable()->index();
            $table->string('project_provider', 64)->nullable();
            $table->string('project_uid', 128)->nullable();
            $table->string('project_creator', 64)->nullable();
            $table->string('thread_id', 64)->nullable()->index();
            $table->string('corr_id', 64)->nullable();
            $table->string('message_id', 191)->nullable();
            $table->string('kind', 32);
            $table->string('capability', 128)->nullable();
            $table->text('input')->nullable();
            $table->string('decision', 32)->index();
            $table->string('reason', 32)->nullable();
            $table->string('owner_decision', 32)->nullable();
            $table->text('result')->nullable();
            $table->text('summary')->nullable();
            $table->json('tools')->nullable();
            $table->decimal('cost', 10, 4)->default(0);
            $table->unique(['sender', 'message_id']);
            $table->index(['sender', 'corr_id']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_audit_log');
    }
};
