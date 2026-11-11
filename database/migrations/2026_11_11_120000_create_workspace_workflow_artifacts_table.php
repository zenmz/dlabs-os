<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    /**
     * Tabel lampiran artefak terenkripsi/beralamat konten (SHA-256) untuk alur kerja multi-agen & task P2P.
     */
    public function up(): void
    {
        Schema::create('workspace_workflow_artifacts', function (Blueprint $table) {
            $table->id();
            $table->uuid('uuid')->unique();
            $table->foreignId('workflow_id')->nullable()->constrained('workspace_workflows')->nullOnDelete();
            $table->string('workflow_step_id', 64)->nullable()->index();
            $table->foreignId('task_id')->nullable()->constrained('workspace_tasks')->nullOnDelete();
            $table->string('name');
            $table->string('hash', 64)->index();
            $table->string('mime_type', 100)->default('application/octet-stream');
            $table->unsignedBigInteger('size_bytes')->default(0);
            $table->string('creator_type', 32)->default('agent');
            $table->string('creator_name')->default('AI Assistant');
            $table->json('metadata')->nullable();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('workspace_workflow_artifacts');
    }
};
