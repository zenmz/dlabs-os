<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // MarketStore forest — VendorOffer tervalidasi (App\Plugins\DMarket\Catalog\VendorOffer).
        // Content-addressed via offerHash(). signer_endpoint_binding_json menyimpan
        // SignerEndpointBinding LENGKAP (dua signature) yang menempel pada offer ini —
        // lihat catatan desain di CatalogIngestPipeline soal kenapa bukan tabel terpisah.
        Schema::create('dmarket_catalog_offers', function (Blueprint $table) {
            $table->string('content_hash', 64)->primary();
            $table->unsignedTinyInteger('schema_version');
            $table->string('network_id');
            $table->string('offer_id');
            $table->string('seller_signer_pubkey', 64);
            $table->string('seller_cert_id');
            $table->string('signer_endpoint_binding_hash', 64);
            $table->string('seller_endpoint_id');
            $table->string('seller_encryption_pubkey', 64);
            $table->string('product_id');
            $table->string('kind');
            $table->unsignedInteger('term_days')->nullable();
            $table->string('currency');
            $table->unsignedBigInteger('amount_minor');
            $table->unsignedBigInteger('valid_from');
            $table->unsignedBigInteger('valid_until');
            $table->text('note')->nullable();
            $table->text('signature');
            $table->json('signer_endpoint_binding_json');
            $table->string('verify_status')->default('quarantined'); // valid|quarantined
            $table->json('missing_refs')->nullable();
            $table->timestamps();

            $table->index(['product_id', 'verify_status']);
            $table->index('offer_id');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_catalog_offers');
    }
};
