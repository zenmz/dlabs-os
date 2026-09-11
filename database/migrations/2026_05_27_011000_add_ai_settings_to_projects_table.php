<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->string('ai_provider')->nullable()->after('db_password');
            $table->string('ai_model')->nullable()->after('ai_provider');
            $table->text('ai_system_message')->nullable()->after('ai_model');
            $table->json('ai_mcp_endpoints')->nullable()->after('ai_system_message');
        });
    }

    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->dropColumn(['ai_provider', 'ai_model', 'ai_system_message', 'ai_mcp_endpoints']);
        });
    }
};
