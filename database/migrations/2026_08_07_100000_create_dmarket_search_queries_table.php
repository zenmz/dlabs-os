<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Query pencarian yang MELEWATI node ini — baik yang ia keluarkan sendiri
 * (`origin` null) maupun yang ia teruskan untuk peer lain (`origin` = peminta yang
 * harus dikirimi jawaban balik).
 *
 * Tabel ini memikul tiga tugas sekaligus, dan ketiganya alasan keamanan, bukan
 * kenyamanan:
 *
 * 1. **Anti-loop** — `query_id` primary key, jadi query yang sama tak pernah
 *    diteruskan dua kali walau datang dari dua jalur (A→B→C→A).
 * 2. **Gerbang jawaban** — jawaban hanya diterima kalau `query_id`-nya ada di sini
 *    dan belum lewat `expires_at`. Jawaban yang tak diminta tak pernah disimpan
 *    (32-market-catalog-and-discovery.md §"Search fan-out").
 * 3. **Reverse-path** — `origin` menyimpan ke mana jawaban harus dipulangkan.
 *    Ini wajib karena mailbox kernel hanya bisa mengirim ke kontak yang punya
 *    `enc_pubkey` (daemons/p2p/src/mailbox.rs), sehingga peer 2-hop TAK BISA
 *    menjawab langsung ke peminta asal.
 *
 * Barisnya FANA — dibuang setelah kedaluwarsa. Ia bukan riwayat pencarian.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dmarket_search_queries', function (Blueprint $table) {
            $table->string('query_id', 64)->primary();
            $table->string('origin')->nullable(); // null = query milik node ini sendiri
            $table->string('terms');
            $table->string('category')->nullable();
            $table->unsignedTinyInteger('ttl');
            $table->unsignedBigInteger('received_at');
            $table->unsignedBigInteger('expires_at');
            $table->unsignedInteger('answers_count')->default(0);
            $table->unsignedInteger('results_count')->default(0);
            $table->timestamps();

            // Kuota query masuk per pengirim per periode + sapuan kedaluwarsa.
            $table->index(['origin', 'received_at']);
            $table->index('expires_at');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_search_queries');
    }
};
