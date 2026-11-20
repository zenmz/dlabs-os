<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Local per-party order (buyer OR seller), not a global CRDT; each side keeps its own row per order_id.
        Schema::create('dmarket_orders', function (Blueprint $table) {
            // Composite PK (order_id, role): one machine can hold two rows for an order_id when it is both buyer and seller (self-order in tests).
            $table->id();
            $table->string('order_id');
            $table->string('role'); // buyer|seller — pihak mana yang menyimpan row ini
            $table->string('status'); // OrderStatus::value

            // Wire object per stage (each struct's toArray() JSON), nullable until that stage is reached.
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
