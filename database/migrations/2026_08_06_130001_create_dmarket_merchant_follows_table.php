<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Penjual yang diikuti node ini — daftar inilah yang menentukan feed mana yang
 * di-subscribe DAN listing siapa yang boleh masuk store.
 *
 * Ini gerbang anti-banjir marketplace: karena listing gratis dibuat dan tak ada
 * otoritas yang menyaring di titik terbit, satu-satunya kendali ada di sisi
 * penerima (52-marketplace/00-listing-and-seller.md §"Kendali spam").
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dmarket_merchant_follows', function (Blueprint $table) {
            $table->string('endpoint_id')->primary();
            $table->string('note')->nullable(); // catatan lokal operator, tak pernah disebar
            $table->unsignedBigInteger('followed_at');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_merchant_follows');
    }
};
