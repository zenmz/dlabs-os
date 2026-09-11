<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Masa coba lokal per produk (docs/10-planning/50-dmarket/50-license/
        // 50-runtime-enforcement.md §Trial). BUKAN objek terverifikasi rantai
        // seperti license_issuer_events — ini catatan lokal yang hanya berarti
        // di mesin ini, karena itu tak punya signature key panas, cuma MAC
        // berbasis machine-id.
        Schema::create('license_trials', function (Blueprint $table) {
            $table->string('product_id')->primary();
            $table->string('node_pubkey', 64)->nullable();
            $table->unsignedBigInteger('started_at');
            $table->unsignedBigInteger('expires_at');
            // High-water mark jam dinding: waktu terbesar yang pernah dilihat.
            // Jam mundur melewatinya di luar toleransi = `clock-suspicious`.
            $table->unsignedBigInteger('last_seen_wall_clock');
            $table->string('mac', 64);
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_trials');
    }
};
