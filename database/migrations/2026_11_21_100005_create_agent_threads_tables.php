<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('agent_threads', function (Blueprint $table) {
            $table->id();
            $table->string('thread_id', 64);
            $table->string('role', 16);
            $table->string('opener', 64)->index();
            $table->string('project_key', 64)->index();
            $table->json('project_ref');
            $table->json('participants');
            $table->string('topic', 200)->default('');
            $table->unsignedInteger('max_turns');
            $table->unsignedInteger('max_wall_s');
            $table->string('materials_ref', 200)->nullable();
            $table->string('state', 16)->index();
            $table->string('close_reason', 16)->nullable();
            $table->unsignedInteger('turns')->default(0);
            $table->unsignedInteger('pending_actions')->default(0);
            $table->timestamp('first_turn_at')->nullable();
            $table->timestamp('waiting_since')->nullable();
            $table->unsignedInteger('waited_seconds')->default(0);
            $table->timestamps();
            $table->unique(['opener', 'thread_id']);
        });

        Schema::create('agent_thread_turns', function (Blueprint $table) {
            $table->id();
            $table->foreignId('agent_thread_id')->index();
            $table->unsignedInteger('turn');
            $table->string('sender', 64);
            $table->string('direction', 8);
            $table->string('capability', 128)->nullable();
            $table->string('status', 32);
            $table->text('text')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->unique(['agent_thread_id', 'turn', 'sender', 'direction']);
        });

        Schema::table('agent_inbound', function (Blueprint $table) {
            $table->unsignedBigInteger('agent_thread_id')->nullable()->index();
        });
    }

    public function down(): void
    {
        Schema::table('agent_inbound', function (Blueprint $table) {
            $table->dropIndex(['agent_thread_id']);
            $table->dropColumn('agent_thread_id');
        });
        Schema::dropIfExists('agent_thread_turns');
        Schema::dropIfExists('agent_threads');
    }
};
