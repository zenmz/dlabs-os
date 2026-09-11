<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Tabel sisi PENERBIT — jurnal idempotensi + chain lokal issuer.
 *
 * `dwallet_registration_journal` adalah write-ahead journal: barisnya ditulis
 * SEBELUM apa pun ditandatangani, dan ditandai `published` sesudah seluruh
 * penerbitan commit. Pola ini sudah terbukti di `license_approval_journal`, dan
 * yang ditutupnya spesifik: "request diproses dua kali karena jawaban pertama
 * tidak sampai". Tanpa jurnal, retry yang wajar dari sisi holder menghasilkan
 * account KEDUA — dan account kedua atas master key yang sama adalah keadaan
 * yang tak punya jalan pulang.
 *
 * `dwallet_blocks`/`dwallet_ledger_transactions` menyimpan chain yang
 * diterbitkan issuer ini sendiri. Replikasi ke node lain adalah F3; sampai
 * saat itu, tabel ini satu-satunya tempat block hidup.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dwallet_registration_journal', function (Blueprint $table) {
            $table->string('request_id')->primary();
            $table->string('account_id')->index();
            $table->string('member_id');
            $table->string('status');
            $table->json('unsigned_payload');
            $table->json('receipt')->nullable();
            $table->string('receipt_signature')->nullable();
            $table->timestamps();
        });

        Schema::create('dwallet_blocks', function (Blueprint $table) {
            $table->string('block_hash')->primary();
            $table->string('issuer_id')->index();
            $table->unsignedBigInteger('ledger_epoch');
            $table->unsignedBigInteger('sequence');
            $table->string('prev_block_hash')->nullable();
            $table->json('header');
            $table->string('issuer_signature');
            $table->unsignedBigInteger('created_at');
            // Kapan block ini benar-benar diterbitkan ke feed. Null = belum —
            // dan itu keadaan yang HARUS bisa dibedakan: block yang tertulis
            // lokal tapi tak pernah disiarkan adalah persis bentuk kegagalan
            // "diterbitkan sukses, tak ada yang menerima" yang pernah terjadi di
            // licensing, dan tanpa kolom ini ia tak meninggalkan jejak apa pun.
            $table->unsignedBigInteger('published_at')->nullable()->index();

            // Dua block dengan (epoch, sequence) sama = fork. UNIQUE membuatnya
            // gagal di titik tulis, bukan jadi dua cabang yang harus diselesaikan
            // belakangan — issuer tidak pernah boleh mem-fork chain-nya sendiri
            // secara tak sengaja.
            $table->unique(['issuer_id', 'ledger_epoch', 'sequence'], 'dwallet_blocks_chain_unique');
        });

        Schema::create('dwallet_ledger_transactions', function (Blueprint $table) {
            $table->string('tx_id')->primary();
            $table->string('block_hash')->index();
            $table->string('intent_ref')->unique();
            $table->string('action');
            $table->string('subject_account_id')->index();
            $table->unsignedBigInteger('account_seq');
            // Posisi transaksi DI DALAM block wajib disimpan: `transactions_root`
            // adalah Merkle atas daftar TERURUT, jadi urutan adalah bagian dari
            // komitmen. Tanpa kolom ini, block yang dibaca ulang dari tabel
            // punya urutan yang ditentukan query planner — dan root hasil
            // rebuild-nya tak akan cocok dengan yang ditandatangani.
            $table->unsignedInteger('position');
            $table->json('payload');

            // `intent_ref` UNIQUE = aturan #12 ditegakkan di DB. Ia menutup celah
            // yang tak bisa ditutup pemeriksaan di kode: dua penulis bersamaan
            // yang sama-sama lolos "cek dulu" sebelum salah satunya menulis.
            $table->unique(['subject_account_id', 'account_seq'], 'dwallet_tx_account_seq_unique');
            $table->unique(['block_hash', 'position'], 'dwallet_tx_block_position_unique');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dwallet_ledger_transactions');
        Schema::dropIfExists('dwallet_blocks');
        Schema::dropIfExists('dwallet_registration_journal');
    }
};
