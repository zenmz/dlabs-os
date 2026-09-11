<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Hasil pencarian — SENGAJA terpisah dari `dmarket_listings`.
 *
 * Store listing berarti "penjual yang kupilih untuk kuikuti", dan gerbang itulah
 * satu-satunya kendali banjir yang dipunyai penerima
 * (52-marketplace/00-listing-and-seller.md §4). Kalau hasil pencarian ikut mendarat
 * di sana, tiap pencarian jadi jalan masuk permanen bagi penjual yang tak pernah
 * dipilih siapa pun — gerbangnya masih ada tapi tak lagi berarti.
 *
 * Jadi hasil di sini bersifat FANA dan berkuota per query. Ia baru pindah ke store
 * sungguhan lewat `merchant:follow`, yaitu saat pemakainya benar-benar memilih.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dmarket_search_results', function (Blueprint $table) {
            $table->id();
            $table->string('query_id', 64);
            $table->string('content_hash', 64);
            $table->string('listing_id');
            $table->string('seller_endpoint_id');
            $table->string('title');
            $table->string('category')->nullable();
            $table->string('currency');
            $table->unsignedBigInteger('amount_minor');
            $table->string('stock_hint');
            $table->string('answered_by');       // penjawab ASLI, bukan perelay
            $table->unsignedTinyInteger('hop');  // 0 = langsung dari kontak sendiri
            $table->json('payload_json');
            $table->unsignedBigInteger('received_at');
            $table->timestamps();

            // Satu listing hanya sekali per query walau sampai lewat dua jalur.
            $table->unique(['query_id', 'content_hash']);
            $table->index('seller_endpoint_id');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_search_results');
    }
};
