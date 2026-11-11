<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    /**
     * Tabel riwayat audit trail terstruktur bagi interaksi multi-agen, alur kerja, task board, dan P2P handover.
     */
    public function up(): void
    {
        Schema::create('workspace_activities', function (Blueprint $table) {
            $table->id();
            $table->uuid('uuid')->unique();
            $table->string('activity_type', 64)->index();
            $table->string('entity_type', 64)->index();
            $table->unsignedBigInteger('entity_id')->nullable()->index();
            $table->string('entity_uuid', 64)->nullable()->index();
            $table->string('actor_type', 32)->default('agent')->index();
            $table->string('actor_name');
            $table->string('actor_endpoint_id', 64)->nullable();
            $table->string('summary');
            $table->json('details')->nullable();
            $table->string('severity', 16)->default('info');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('workspace_activities');
    }
};
