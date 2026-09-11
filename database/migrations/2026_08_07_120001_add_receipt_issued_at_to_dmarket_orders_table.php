<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Penanda "pesanan ini sudah kusaksikan". Dipakai `market:order:show` untuk
 * mengingatkan pesanan yang sudah berujung tapi belum diberi kesaksian — tanpa
 * pengingat, reputasi hanya akan terisi dari orang yang kebetulan ingat.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->unsignedBigInteger('receipt_issued_at')->nullable()->after('fulfillment_json');
        });
    }

    public function down(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->dropColumn('receipt_issued_at');
        });
    }
};
