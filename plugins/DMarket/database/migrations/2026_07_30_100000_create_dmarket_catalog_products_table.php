<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // MarketStore forest — ProductDefinition tervalidasi (App\Plugins\DMarket\Catalog\ProductDefinition).
        // Content-addressed, append-only per catalog_version (paralel license_issuer_events).
        Schema::create('dmarket_catalog_products', function (Blueprint $table) {
            $table->string('content_hash', 64)->primary();
            $table->unsignedTinyInteger('schema_version');
            $table->string('network_id');
            $table->string('product_id');
            $table->string('display_name');
            $table->text('description')->nullable();
            $table->json('available_kinds');
            $table->json('allowed_terms_days')->nullable();
            $table->string('min_kernel');
            $table->string('max_kernel')->nullable();
            $table->string('terms_version');
            $table->string('terms_hash', 64);
            $table->string('status'); // active|retired — bagian payload SIGNED, beda sumbu dari verify_status
            $table->unsignedInteger('catalog_version');
            $table->unsignedBigInteger('published_at');
            $table->string('publisher_cert_id');
            $table->text('signature');
            $table->string('verify_status')->default('quarantined'); // valid|quarantined
            $table->json('missing_refs')->nullable();
            $table->timestamps();

            $table->index(['product_id', 'catalog_version']);
            $table->index(['product_id', 'verify_status']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_catalog_products');
    }
};
