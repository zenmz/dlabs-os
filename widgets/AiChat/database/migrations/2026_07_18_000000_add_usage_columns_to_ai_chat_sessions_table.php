<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('ai_chat_sessions', function (Blueprint $table) {
            $table->unsignedInteger('message_count')->default(0);
            $table->decimal('total_cost_usd', 10, 4)->default(0);
            $table->timestamp('last_message_at')->nullable();
        });
    }

    public function down(): void
    {
        Schema::table('ai_chat_sessions', function (Blueprint $table) {
            $table->dropColumn(['message_count', 'total_cost_usd', 'last_message_at']);
        });
    }
};
