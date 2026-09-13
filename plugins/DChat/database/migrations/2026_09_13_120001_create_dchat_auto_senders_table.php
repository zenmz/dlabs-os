<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Pengirim yang kirimannya dipasang tanpa ditanya. Hanya bisa diisi dari mesin
        // ini sendiri (`dchat:auto-accept`), karena node tanpa layar tak punya siapa pun
        // untuk mengklik tawaran.
        Schema::create('dchat_auto_senders', function (Blueprint $table) {
            $table->id();
            $table->string('endpoint_id', 64)->unique();
            $table->string('label')->nullable();
            $table->timestamp('enabled_at');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dchat_auto_senders');
    }
};
