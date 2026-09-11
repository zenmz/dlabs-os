<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    /**
     * Run the migrations.
     */
    public function up(): void
    {
        Schema::table('project_processes', function (Blueprint $table) {
            $table->boolean('is_external')->default(false)->after('port');
            $table->string('external_conf_path')->nullable()->after('is_external');
            $table->string('external_program_name')->nullable()->after('external_conf_path');
        });
    }

    /**
     * Reverse the migrations.
     */
    public function down(): void
    {
        Schema::table('project_processes', function (Blueprint $table) {
            $table->dropColumn(['is_external', 'external_conf_path', 'external_program_name']);
        });
    }
};
