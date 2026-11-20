<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Local per-product trial: not a chain-verified object, only meaningful on this machine, so it carries a machine-id MAC instead of a signature.
        Schema::create('license_trials', function (Blueprint $table) {
            $table->string('product_id')->primary();
            $table->string('node_pubkey', 64)->nullable();
            $table->unsignedBigInteger('started_at');
            $table->unsignedBigInteger('expires_at');
            // Wall-clock high-water mark; a clock moved back beyond tolerance = `clock-suspicious`.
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
