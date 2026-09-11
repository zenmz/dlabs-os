<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dmarket_ops_signing_requests', function (Blueprint $table) {
            // Diisi saat "ajukan" — pubkey dari HotKeyVault yang digenerate+dienkripsi
            // passphrase pemohon sendiri (bukan lagi digenerate server saat "terbitkan").
            $table->string('holder_pubkey')->nullable()->after('cert_id');
        });
    }

    public function down(): void
    {
        Schema::table('dmarket_ops_signing_requests', function (Blueprint $table) {
            $table->dropColumn('holder_pubkey');
        });
    }
};
