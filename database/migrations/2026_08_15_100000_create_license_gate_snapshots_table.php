<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/** Daily core-gate readiness trail, the evidence required before `licensing.core_gate` may be enabled; one row per day (`observed_on` unique). */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('license_gate_snapshots', function (Blueprint $table) {
            $table->id();
            $table->date('observed_on')->unique();

            // Core decision as-is (LicenseService::status; does not start a trial).
            $table->string('core_status');
            $table->boolean('core_allowed');

            // Trials actually running on this install, per product; with the gate off no core trial exists, so a live one (e.g. dlabsos-dkit) proves the mechanism.
            $table->json('trials');
            $table->boolean('clock_suspicious')->default(false);

            // Forest freshness (LicenseFreshness): an indicator, not a gate.
            $table->boolean('stale')->default(false);
            $table->boolean('forked')->default(false);

            // Impact if armed on that day.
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
