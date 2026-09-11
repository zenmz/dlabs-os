<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dmarket_ops_signing_requests', function (Blueprint $table) {
            $table->id();
            // UUID eksternal (bukan PK) — dipakai lagi sebagai request_id ceremony
            // saat issue, supaya traceable ujung ke ujung ke license_approval_journal.
            $table->uuid('request_id')->unique();
            $table->string('cert_type')->default('operational-signer');
            $table->string('cert_id');
            $table->json('product_scope');
            $table->json('capabilities')->nullable();
            $table->unsignedInteger('quota')->nullable();
            $table->unsignedBigInteger('not_before');
            $table->unsignedBigInteger('not_after');
            // Catatan manual siapa/apa yang minta — placeholder sekarang (source=local),
            // nanti diisi dari identitas pengirim P2P (source=p2p).
            $table->string('holder_label')->nullable();
            $table->string('source')->default('local');
            $table->string('status')->default('pending');
            $table->json('result')->nullable();
            $table->text('error_message')->nullable();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_ops_signing_requests');
    }
};
