<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Node yang MESIN INI kelola. Arah sebaliknya tinggal di `dnode_admins` —
        // dua tabel, bukan satu dengan kolom arah: keduanya diisi oleh peristiwa yang
        // berbeda dan dibaca oleh gerbang yang berbeda.
        Schema::create('dnode_nodes', function (Blueprint $table) {
            $table->id();
            $table->string('endpoint_id', 64)->unique();
            $table->string('label')->nullable();
            $table->string('nickname')->nullable();
            // Apa yang node itu bilang bisa ia lakukan (build frontend, jalankan daemon,
            // versi kernel). Dilaporkan node itu sendiri saat adopsi — dipakai menolak
            // kiriman yang pasti gagal di sana, bukan sebagai klaim yang dipercaya buta.
            $table->json('capabilities')->nullable();
            $table->timestamp('adopted_at')->nullable();
            $table->timestamp('last_seen_at')->nullable();
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dnode_nodes');
    }
};
