<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Order lokal per-pihak (buyer ATAU seller) — BUKAN CRDT global, sesuai
        // 35-order-protocol.md §"Data lokal operator". Buyer & seller masing-masing
        // simpan row sendiri utk order_id yang sama di DB masing-masing (single-user
        // per node, tak ada konflik).
        Schema::create('dmarket_orders', function (Blueprint $table) {
            // PK komposit (order_id, role) — BUKAN order_id saja: order_id dijamin unik
            // global (UUID dibuat buyer), tapi satu mesin secara teori bisa punya DUA
            // row utk order_id yang sama kalau mesin itu jadi buyer DAN seller sekaligus
            // (mis. self-order saat testing/fixture CLI single-node). Produksi normal
            // (buyer/seller di 2 mesin/DB terpisah) tetap cuma 1 row per order_id per DB.
            $table->id();
            $table->string('order_id');
            $table->string('role'); // buyer|seller — pihak mana yang menyimpan row ini
            $table->string('status'); // OrderStatus::value

            // Wire object per tahap (JSON toArray() masing-masing struct), nullable
            // sampai tahap itu tercapai.
            $table->json('request_json');
            $table->json('accepted_json')->nullable();
            $table->json('payment_reported_json')->nullable();
            $table->json('approved_json')->nullable();

            // approval -> event mapping (diisi seller saat approve()).
            $table->string('license_id')->nullable();
            $table->string('license_event_hash')->nullable();

            $table->text('payment_note')->nullable();
            $table->string('reason_code')->nullable(); // rejected/cancelled/payment_problem

            $table->timestamps();

            $table->unique(['order_id', 'role']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_orders');
    }
};
