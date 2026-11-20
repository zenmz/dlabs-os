<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/** Counterparty endpoint stored on the order row; nullable so pre-M3 rows stay readable (callers fall back to `request_json`). */
return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->string('counterparty_endpoint_id')->nullable()->after('vertical');

            // Marketplace vertical tail (shipment + delivery + dispute notes): one column since they are only meaningful together.
            $table->json('fulfillment_json')->nullable()->after('approved_json');
        });
    }

    public function down(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->dropColumn(['counterparty_endpoint_id', 'fulfillment_json']);
        });
    }
};
