<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/** Marks an order as witnessed; `market:order:show` uses it to remind about finished orders still without a testimony. */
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
