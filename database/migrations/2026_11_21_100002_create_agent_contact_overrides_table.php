<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_contact_overrides', function (Blueprint $table) {
            $table->string('endpoint_id', 64)->primary();
            $table->string('override', 16);
            $table->timestamps();
        });

        Schema::create('agent_private_projects', function (Blueprint $table) {
            $table->string('project_key', 64)->primary();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_private_projects');
        Schema::dropIfExists('agent_contact_overrides');
    }
};
