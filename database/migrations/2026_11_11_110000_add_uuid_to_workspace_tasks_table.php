<?php

use App\Models\WorkspaceTask;
use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Str;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('workspace_tasks', function (Blueprint $table) {
            $table->string('uuid', 64)->nullable()->unique()->after('id');
        });

        // Isi uuid untuk seluruh task yang sudah ada di database
        foreach (WorkspaceTask::whereNull('uuid')->cursor() as $task) {
            $task->uuid = (string) Str::uuid();
            $task->saveQuietly();
        }
    }

    public function down(): void
    {
        Schema::table('workspace_tasks', function (Blueprint $table) {
            $table->dropUnique(['uuid']);
            $table->dropColumn('uuid');
        });
    }
};
