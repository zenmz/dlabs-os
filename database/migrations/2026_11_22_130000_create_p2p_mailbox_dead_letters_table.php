<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('p2p_mailbox_dead_letters', function (Blueprint $table) {
            $table->id();
            $table->string('app', 64);
            $table->string('item_id', 191);
            $table->string('msg_type', 64)->nullable();
            $table->string('sender', 64)->nullable();
            $table->longText('payload')->nullable();
            $table->boolean('payload_truncated')->default(false);
            $table->text('error');
            $table->unsignedInteger('failures');
            $table->timestamp('first_failed_at');
            $table->timestamp('parked_at')->index();
            $table->index(['app', 'item_id']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('p2p_mailbox_dead_letters');
    }
};
