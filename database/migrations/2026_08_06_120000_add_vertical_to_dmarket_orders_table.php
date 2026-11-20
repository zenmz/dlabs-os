<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/** Order vertical (`App\Commerce\Order\OrderVertical`) selecting the transition map; defaults to `license` because all existing orders are licence orders. */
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
