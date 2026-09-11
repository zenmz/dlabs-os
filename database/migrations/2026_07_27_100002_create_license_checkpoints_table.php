<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Optimasi bootstrap/audit saja, BUKAN consensus root (22-license-replication-and-verification.md).
        Schema::create('license_checkpoints', function (Blueprint $table) {
            $table->id();
            $table->unsignedBigInteger('generated_at');
            $table->json('authority_heads');
            $table->json('issuer_heads');
            $table->string('merkle_root_of_events', 64);
            $table->string('signer_cert_id');
            $table->text('signature');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_checkpoints');
    }
};
