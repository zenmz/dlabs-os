<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Materialized LicenseFold::fold() view, not the source of truth (license_issuer_events); may be rebuilt anytime.
        Schema::create('license_entitlement_cache', function (Blueprint $table) {
            $table->string('license_id')->primary();
            $table->string('product_id')->index();
            $table->string('node_pubkey', 64)->nullable();
            $table->string('kind')->nullable();
            $table->string('state'); // absent|active|expired|revoked|quarantined
            $table->unsignedBigInteger('effective_expiry')->nullable();
            $table->string('reason_code')->nullable();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_entitlement_cache');
    }
};
