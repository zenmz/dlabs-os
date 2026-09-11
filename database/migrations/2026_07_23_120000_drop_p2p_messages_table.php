<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    /**
     * Riwayat percakapan sekarang satu sumber: store CRDT daemon (Automerge, disync
     * antar-peer) — dibaca UI langsung via GET /crdt/messages. Cache SQLite interim
     * `p2p_messages` (yang bisa divergen dari CRDT) tak lagi dipakai; drop.
     */
    public function up(): void
    {
        Schema::dropIfExists('p2p_messages');
    }

    public function down(): void
    {
        Schema::create('p2p_messages', function (Blueprint $table) {
            $table->id();
            $table->string('topic', 64)->index();
            $table->string('author');
            $table->text('text');
            $table->unsignedBigInteger('sent_at');
            $table->timestamps();
            $table->unique(['topic', 'author', 'sent_at']);
        });
    }
};
