<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Write-ahead idempotency journal (Fase 3, Langkah 1 poin 1): unsigned_payload
        // disimpan SEBELUM sign, supaya retry pasca-crash me-replay payload identik
        // (event_hash sama, sign ulang ed25519 deterministik) alih-alih menghitung
        // ulang sequence/issue_counter dari tip yang mungkin sudah bergeser.
        Schema::create('license_approval_journal', function (Blueprint $table) {
            $table->string('request_id')->primary();
            $table->string('object_type'); // issuer-event|authority-event
            $table->string('action');
            $table->json('unsigned_payload');
            $table->string('event_hash', 64)->index();
            $table->string('status')->default('pending'); // pending|signed|published
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_approval_journal');
    }
};
