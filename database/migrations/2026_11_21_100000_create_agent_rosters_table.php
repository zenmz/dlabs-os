<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_rosters', function (Blueprint $table) {
            $table->string('project_key', 64)->primary();
            $table->string('provider', 64);
            $table->string('uid', 128);
            $table->string('creator', 64)->index();
            $table->unsignedBigInteger('version');
            $table->string('title')->default('');
            $table->string('repo_hint', 512)->nullable();
            $table->json('members');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_rosters');
    }
};
