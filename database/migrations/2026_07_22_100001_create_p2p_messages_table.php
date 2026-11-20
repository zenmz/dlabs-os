<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Interim message history (App\Models\P2pMessage); live source is gossip, this is a durability cache.
        Schema::create('p2p_messages', function (Blueprint $table) {
            $table->id();
            $table->string('topic', 64)->index(); // 32-byte hex conversation
            $table->string('author');              // endpoint_id pengarang
            $table->text('text');
            $table->unsignedBigInteger('sent_at'); // epoch ms
            $table->timestamps();

            // Dedup: the same message (topic+author+ts) can arrive via gossip and local echo.
            $table->unique(['topic', 'author', 'sent_at']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('p2p_messages');
    }
};
