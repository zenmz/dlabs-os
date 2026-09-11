<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Alamat & kontak penerima untuk pesanan barang fisik
 * (52-marketplace/10-fulfillment-and-disputes.md §3).
 *
 * Tabel ini memegang satu-satunya salinan PII di klaster DMarket, dan aturannya
 * keras: isinya TIDAK PERNAH masuk objek bertanda tangan, feed, atau broadcast apa
 * pun — yang beredar hanya `contact_hash`.
 *
 * `purge_after` diisi saat pesanan mencapai ujungnya (received/disputed). Retensi
 * default 90 hari: cukup untuk sengketa yang muncul belakangan, tapi bukan
 * "disimpan selamanya untuk riwayat" yang dilarang dokumen. Purge menghapus baris
 * ini; `contact_hash` di objek `Shipment` tetap hidup, jadi sengketa lama masih bisa
 * dibuktikan tanpa alamatnya masih tersimpan.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dmarket_order_contacts', function (Blueprint $table) {
            $table->id();
            $table->string('order_id');
            $table->string('role'); // pemilik baris: buyer (salinan sendiri) | seller (yang diterima)
            $table->string('recipient_name');
            $table->string('phone');
            $table->json('address_lines');
            $table->string('postal_code')->nullable();
            $table->text('notes')->nullable();
            $table->string('contact_hash', 64);
            $table->unsignedBigInteger('received_at');
            $table->unsignedBigInteger('purge_after')->nullable(); // null = pesanan belum berujung
            $table->timestamps();

            $table->unique(['order_id', 'role']);
            $table->index('purge_after');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_order_contacts');
    }
};
