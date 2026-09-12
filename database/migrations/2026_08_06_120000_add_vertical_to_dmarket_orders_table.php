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
 * Tabelnya sendiri dibuat `2026_07_28_100000_create_dmarket_orders_table`, kini
 * bertetangga di folder ini bersama pemiliknya.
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
