<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // LicensePayload PRIVAT milik license yang diterbitkan/diimpor node ini sendiri
        // (App\Licensing\License\LicensePayload::toArray()) — tak pernah beredar lewat
        // feed() publik, cuma lewat LicenseBundle file-based (export/import).
        Schema::create('license_bundle_vault', function (Blueprint $table) {
            $table->string('license_commitment', 64)->primary();
            $table->string('license_id')->index();
            $table->json('payload');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_bundle_vault');
    }
};
