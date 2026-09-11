<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Endpoint lawan transaksi, disimpan langsung di baris order.
 *
 * Sebelum ini `OrderService::reportPayment()/cancel()/reject()` menggalinya dengan
 * `OrderRequest::fromArray($record->request_json)` — cara yang diam-diam
 * mengasumsikan SEMUA order berbentuk objek vertikal lisensi. Begitu vertikal
 * marketplace punya wire object sendiri (M3), asumsi itu pecah: request-nya
 * `ListingOrderRequest`, bentuknya beda, dan parsing-nya melempar.
 *
 * Kolomnya nullable supaya baris lama (sebelum M3) tetap terbaca; pemanggil jatuh
 * balik ke `request_json` kalau kosong.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dmarket_orders', function (Blueprint $table) {
            $table->string('counterparty_endpoint_id')->nullable()->after('vertical');

            // Ekor vertikal marketplace: shipment + delivery + daftar catatan sengketa.
            // Satu kolom, bukan tiga: ketiganya hanya berarti bersama-sama, tak pernah
            // dikueri terpisah, dan sengketa jumlahnya banyak-per-order.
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
