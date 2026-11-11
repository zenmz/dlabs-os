<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('workspace_workflows', function (Blueprint $table) {
            $table->id();
            $table->string('uuid', 64)->unique();
            $table->string('title');
            $table->text('description')->nullable();
            $table->string('status', 32)->default('active');
            $table->unsignedInteger('current_step_index')->default(0);
            $table->json('steps');
            $table->json('context')->nullable();
            $table->string('created_by')->nullable();
            $table->timestamp('completed_at')->nullable();
            $table->timestamps();

            $table->index('status');
        });

        Schema::table('workspace_tasks', function (Blueprint $table) {
            $table->unsignedBigInteger('workflow_id')->nullable()->index()->after('id');
            $table->string('workflow_step_id', 64)->nullable()->index()->after('workflow_id');
        });
    }

    public function down(): void
    {
        Schema::table('workspace_tasks', function (Blueprint $table) {
            $table->dropIndex(['workflow_id']);
            $table->dropIndex(['workflow_step_id']);
            $table->dropColumn(['workflow_id', 'workflow_step_id']);
        });

        Schema::dropIfExists('workspace_workflows');
    }
};
