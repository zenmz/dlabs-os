<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Vertikal transaksi order (`App\Commerce\Order\OrderVertical`) — menentukan peta
 * transisi mana yang berlaku, dan dengan itu apakah order boleh berakhir di
 * penerbitan lisensi.
 *
 * Default `license` disengaja: seluruh order yang sudah ada memang order lisensi,
 * dan membiarkan kolomnya null akan membuat baris lama tak punya state machine.
 *
 * Tabelnya sendiri dibuat migration di packages/dmarket-licensing-kit/ dan SENGAJA
 * tidak dipindah ke sini walau tabelnya kini milik core: berkas itu sudah tercatat
 * dijalankan di DB yang hidup, dan memindahkannya membuat Laravel menganggapnya
 * migration baru lalu mencoba CREATE TABLE ulang.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->string('vertical')->default('license')->after('role');
        });
    }

    public function down(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->dropColumn('vertical');
        });
    }
};
