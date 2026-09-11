<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Jejak harian kesiapan gerbang core — bukti yang ditunggu sebelum
 * `licensing.core_gate` boleh dinyalakan (satu-satunya saklar yang bisa
 * mengunci pemiliknya sendiri dari desktopnya).
 *
 * Satu baris per hari (`observed_on` unique): tanpa jejak historis, masa coba
 * yang sempat salah hitung di suatu hari tak akan bisa ditunjukkan kemudian.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('license_gate_snapshots', function (Blueprint $table) {
            $table->id();
            $table->date('observed_on')->unique();

            // Keputusan core APA ADANYA (LicenseService::status — tak memulai trial).
            $table->string('core_status');
            $table->boolean('core_allowed');

            // Masa coba yang benar-benar berjalan di instalasi ini, per produk.
            // Bukan hanya core: selama gerbang mati, trial core belum pernah
            // lahir — yang membuktikan mekanismenya bekerja adalah trial yang
            // memang sedang hidup (mis. dlabsos-dkit).
            $table->json('trials');
            $table->boolean('clock_suspicious')->default(false);

            // Kesegaran forest (LicenseFreshness) — indikator, bukan gerbang.
            $table->boolean('stale')->default(false);
            $table->boolean('forked')->default(false);

            // Dampak kalau diarmir pada hari itu.
            $table->unsignedInteger('would_block_count')->default(0);
            $table->json('would_block_slugs');

            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_gate_snapshots');
    }
};
