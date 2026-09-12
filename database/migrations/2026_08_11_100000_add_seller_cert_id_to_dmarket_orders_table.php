<?php

use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/**
 * Cert penjual pemilik offer yang dipesan — diturunkan LOKAL dari
 * `StoredVendorOffer` saat order masuk, bukan diklaim pengirim lewat kawat.
 *
 * Sebelum ini satu-satunya cara mengetahui "order ini untuk siapa" adalah
 * menggali `request_json->offer_hash` lalu melihat katalog. Akibatnya inbox
 * penjual tak bisa disaring (order reseller muncul di panel admin, dan
 * sebaliknya) dan `LicenseOrderService::approve()` tak bisa memastikan cert
 * penerbit memang pemilik offer.
 *
 * Kolom, bukan lookup katalog murni: mesin yang di-restore tanpa katalog bukan
 * cuma kehilangan tampilan — ia kehilangan kemampuan meng-approve order sah
 * yang sudah dibayar. Idiomnya sama dengan `counterparty_endpoint_id`
 * (2026_08_07_110000): kolom dulu, `request_json` sebagai jalan mundur.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->string('seller_cert_id')->nullable()->after('counterparty_endpoint_id');
            $table->index(['role', 'vertical', 'seller_cert_id'], 'dmarket_orders_inbox_index');
        });

        // Backfill di PHP, bukan SQL JSON-path: sintaksnya berbeda antara SQLite
        // dan MySQL, dan tabel ini kecil (single-user node).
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
