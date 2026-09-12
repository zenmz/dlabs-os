<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Penarikan release (App\Plugins\DMarket\Package\PackageWithdrawal) — event terpisah,
        // TIDAK menghapus baris release. Install baru diblokir dgn menanyakan tabel ini
        // (PackageStore::isWithdrawn()), release lama tetap dapat diverifikasi.
        Schema::create('dmarket_package_withdrawals', function (Blueprint $table) {
            $table->string('content_hash', 64)->primary();
            $table->unsignedTinyInteger('schema_version');
            $table->string('network_id');
            $table->string('withdrawal_id');
            $table->string('release_id');
            $table->string('reason_code');
            $table->unsignedBigInteger('issued_at');
            $table->string('release_signer_cert_id');
            $table->text('signature');
            $table->string('verify_status')->default('quarantined'); // valid|quarantined
            $table->json('missing_refs')->nullable();
            $table->timestamps();

            $table->index(['release_id', 'verify_status']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_package_withdrawals');
    }
};
