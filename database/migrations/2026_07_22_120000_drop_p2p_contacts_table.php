<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Kontak P2P pindah dari SQLite ke store CRDT daemon (contacts.automerge) — lihat
 * daemons/p2p/src/crdt.rs. Tabel p2p_contacts tak dipakai lagi (P2pController proxy
 * ke daemon via P2pService). down() bikin ulang tabel agar tetap reversible.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::dropIfExists('p2p_contacts');
    }

    public function down(): void
    {
        Schema::create('p2p_contacts', function (Blueprint $table) {
            $table->id();
            $table->string('endpoint_id')->unique();
            $table->string('name')->nullable();
            $table->timestamps();
        });
    }
};
