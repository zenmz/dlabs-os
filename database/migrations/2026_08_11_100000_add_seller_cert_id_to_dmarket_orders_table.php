<?php

use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/** Seller cert owning the ordered offer, derived locally from `StoredVendorOffer` (not claimed by the sender); a column rather than a catalog lookup so restored machines can still approve paid orders, with `request_json` as fallback. */
return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->string('seller_cert_id')->nullable()->after('counterparty_endpoint_id');
            $table->index(['role', 'vertical', 'seller_cert_id'], 'dmarket_orders_inbox_index');
        });

        // Backfill in PHP: JSON-path SQL differs between SQLite and MySQL, and the table is small.
        foreach (DB::table('dmarket_orders')->where('role', 'seller')->select('id', 'request_json')->cursor() as $row) {
            $offerHash = json_decode($row->request_json ?? '{}', true)['offer_hash'] ?? null;
            if ($offerHash === null) {
                continue;
            }

            $certId = StoredVendorOffer::query()->whereKey($offerHash)->value('seller_cert_id');
            if ($certId !== null) {
                DB::table('dmarket_orders')->where('id', $row->id)->update(['seller_cert_id' => $certId]);
            }
        }
    }

    public function down(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->dropIndex('dmarket_orders_inbox_index');
            $table->dropColumn('seller_cert_id');
        });
    }
};
