<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_outbound', function (Blueprint $table) {
            $table->string('corr_id', 64)->primary();
            $table->string('recipient', 64)->index();
            $table->string('kind', 16);
            $table->string('capability', 128);
            $table->string('project_key', 64)->nullable();
            $table->json('project_ref')->nullable();
            $table->string('thread_id', 64)->nullable()->index();
            $table->unsignedInteger('turn')->nullable();
            $table->string('status', 32)->index();
            $table->string('reason', 32)->nullable();
            $table->json('result')->nullable();
            $table->timestamp('answered_at')->nullable();
            $table->timestamp('deadline_at')->nullable()->index();
            $table->boolean('expired_locally')->default(false);
            $table->timestamps();
        });

        Schema::create('agent_peer_cards', function (Blueprint $table) {
            $table->string('endpoint_id', 64);
            $table->string('agent', 64);
            $table->json('capabilities');
            $table->timestamps();
            $table->primary(['endpoint_id', 'agent']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('agent_peer_cards');
        Schema::dropIfExists('agent_outbound');
    }
};
