<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Listing marketplace (`App\Marketplace\Listing\Listing`) — barang fisik yang
 * dijual peer, self-signed tanpa rantai cert.
 *
 * Content-addressed & append-only seperti store lain di klaster ini: ubah harga =
 * baris baru dengan `listing_version` lebih tinggi, berhenti jualan = baris baru
 * berstatus `retired`. Tak ada UPDATE in-place dan tak ada delete domain — yang
 * boleh dihapus hanya cache lokal saat berhenti mengikuti penjual.
 *
 * `payload_json` menyimpan objek utuh supaya baris bisa direkonstruksi jadi
 * `Listing` (termasuk media & shipping_regions) tanpa menambah kolom per-field
 * yang tak pernah dikueri.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dmarket_listings', function (Blueprint $table) {
            $table->string('content_hash', 64)->primary();
            $table->unsignedTinyInteger('schema_version');
            $table->string('network_id');
            $table->string('listing_id');
            $table->string('seller_signer_pubkey', 64);
            $table->string('seller_endpoint_id');
            $table->string('title');
            $table->string('category')->nullable();
            $table->string('currency');
            $table->unsignedBigInteger('amount_minor');
            $table->string('stock_hint');
            $table->string('status'); // active|retired
            $table->unsignedInteger('listing_version');
            $table->unsignedBigInteger('published_at');
            $table->text('signature');
            $table->json('payload_json');
            $table->string('verify_status')->default('valid'); // valid saja — listing tak menunggu objek lain
            $table->timestamps();

            // Kueri utama: versi tertinggi satu listing, dan seluruh listing satu penjual.
            $table->index(['listing_id', 'listing_version']);
            $table->index(['seller_endpoint_id', 'status']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_listings');
    }
};
