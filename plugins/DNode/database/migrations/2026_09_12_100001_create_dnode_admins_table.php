<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Endpoint yang berhak MEMASANG PAKET di mesin ini. Satu-satunya gerbang
        // `install-request`; baris di sini hanya lahir dari permintaan yang diterima
        // orang di depan mesin ini.
        Schema::create('dnode_admins', function (Blueprint $table) {
            $table->id();
            $table->string('endpoint_id', 64)->unique();
            $table->string('label')->nullable();
            $table->timestamp('granted_at');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dnode_admins');
    }
};
