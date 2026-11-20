<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_repo_bindings', function (Blueprint $table) {
            $table->string('project_key', 64)->primary();
            $table->string('path', 1024);
            $table->string('repo_hint_at_confirm', 512)->nullable();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_repo_bindings');
    }
};
