<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Riwayat pesan interim (lihat App\Models\P2pMessage). Sumber live = gossip;
        // tabel ini cache durability sampai Automerge menggantikannya.
        Schema::create('p2p_messages', function (Blueprint $table) {
            $table->id();
            $table->string('topic', 64)->index(); // 32-byte hex conversation
            $table->string('author');              // endpoint_id pengarang
            $table->text('text');
            $table->unsignedBigInteger('sent_at'); // epoch ms
            $table->timestamps();

            // Dedup: pesan sama (topic+author+ts) bisa datang dari gossip + echo lokal.
            $table->unique(['topic', 'author', 'sent_at']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('p2p_messages');
    }
};
