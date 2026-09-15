<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    private const KOLOM = ['ai_provider', 'ai_model', 'ai_system_message', 'ai_mcp_endpoints'];

    public function up(): void
    {
        // Sisa config AI per-project dari admin lama yang sudah dibuang; pembacanya
        // (AiConfigService::resolveForProject) tak pernah dipanggil siapa pun.
        Schema::table('projects', function (Blueprint $table) {
            $table->dropColumn(array_values(array_filter(
                self::KOLOM,
                fn (string $kolom) => Schema::hasColumn('projects', $kolom)
            )));
        });
    }

    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->string('ai_provider')->nullable();
            $table->string('ai_model')->nullable();
            $table->text('ai_system_message')->nullable();
            $table->json('ai_mcp_endpoints')->nullable();
        });
    }
};
