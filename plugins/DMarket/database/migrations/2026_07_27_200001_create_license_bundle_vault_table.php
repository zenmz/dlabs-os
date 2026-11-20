<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Private LicensePayload of licenses this node issued/imported; never on the public feed(), only via file-based LicenseBundle.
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
