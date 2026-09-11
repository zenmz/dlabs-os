<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Kesaksian transaksi (38-reputation-and-trust-graph.md §2).
 *
 * Content-addressed seperti store lain di klaster ini, dengan satu tambahan yang
 * menentukan: **unique `(order_ref_hash, witness_endpoint_id)`** — satu penyaksi
 * hanya boleh punya satu kesaksian per transaksi. Tanpa itu, seorang penyaksi bisa
 * melipatgandakan pengaruhnya dari satu order saja, dan seluruh pembobotan jarak
 * sosial jadi sia-sia.
 *
 * `content_hash` berubah saat counter-signature masuk? TIDAK — hash dihitung dari
 * `payload()` yang tak memuat tanda tangan mana pun, jadi versi sepihak dan versi
 * dua-tanda-tangan adalah baris yang SAMA, cuma kolom `has_countersignature`-nya
 * berubah. Itu memang yang diinginkan: pengakuan menyusul, bukan objek baru.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dmarket_trade_receipts', function (Blueprint $table) {
            $table->string('content_hash', 64)->primary();
            $table->string('receipt_id');
            $table->string('order_ref_hash', 64);
            $table->string('witness_endpoint_id');
            $table->string('subject_endpoint_id');
            $table->string('role');     // peran penyaksi: buyer|seller
            $table->string('outcome');  // completed|disputed|cancelled
            $table->unsignedTinyInteger('rating')->nullable();
            $table->boolean('has_countersignature')->default(false);
            // Diisi saat receipt sepihak dikirim; dipakai menandai "lawan tak
            // menanggapi" setelah masa tenggang. Penanda TAMPILAN, bukan hukuman.
            $table->unsignedBigInteger('awaiting_since')->nullable();
            $table->unsignedBigInteger('completed_at');
            $table->json('payload_json');
            $table->unsignedBigInteger('received_at');
            $table->timestamps();

            $table->unique(['order_ref_hash', 'witness_endpoint_id']);
            $table->index(['subject_endpoint_id', 'has_countersignature']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_trade_receipts');
    }
};
