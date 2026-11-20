<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

// Contacts moved to the daemon CRDT store (daemons/p2p/src/crdt.rs); down() recreates the table to stay reversible.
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
