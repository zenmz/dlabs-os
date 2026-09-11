<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Store REPLIKA — apa yang node ini **dengar** dari pool, bukan apa yang ia
 * terbitkan.
 *
 * Pemisahan ini bukan selera penataan. `dwallet_blocks` (issuer-kit) memasang
 * `UNIQUE(issuer_id, ledger_epoch, sequence)` dengan sengaja: issuer tidak
 * pernah boleh mem-fork chain-nya sendiri, jadi percobaan itu harus gagal di
 * titik tulis. Di sisi penerima yang berlaku justru kebalikannya — exit
 * criteria F3 menuntut **kedua cabang tersimpan**, karena dua block yang
 * mengklaim sequence yang sama adalah bukti equivocation yang dibutuhkan
 * `fork_evidence` untuk slash (F6). Kalau replika menulis ke tabel issuer,
 * cabang kedua ditolak DB dan buktinya lenyap persis pada peristiwa yang paling
 * ingin dibuktikan.
 *
 * Karena itu di sini TIDAK ADA unique atas `(issuer, epoch, sequence)`, tidak
 * ada unique atas `intent_ref`, dan tidak ada unique atas
 * `(subject_account_id, account_seq)`: seluruh aturan itu tetap ditegakkan —
 * oleh `NodeValidator` terhadap cabang canonical — tapi menegakkannya lewat
 * constraint DB di sini akan membuat node membuang bukti pelanggarannya.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dwallet_replica_blocks', function (Blueprint $table) {
            $table->string('block_hash')->primary();
            $table->string('pool_id')->index();
            $table->string('issuer_id');
            $table->unsignedBigInteger('ledger_epoch');
            $table->unsignedBigInteger('sequence');
            $table->string('prev_block_hash')->nullable()->index();
            $table->json('header');
            $table->string('issuer_signature');
            $table->unsignedBigInteger('received_at');

            // Indeks, BUKAN unique: dua baris di sini dengan (issuer, epoch,
            // sequence) sama = fork yang tersimpan lengkap, dan itu tujuannya.
            $table->index(['issuer_id', 'ledger_epoch', 'sequence'], 'dwallet_replica_chain_index');
        });

        Schema::create('dwallet_replica_transactions', function (Blueprint $table) {
            $table->id();
            $table->string('block_hash')->index();
            $table->string('tx_id')->index();
            $table->unsignedInteger('position');
            $table->json('payload');

            // Satu transaksi yang sama bisa muncul di KEDUA cabang fork — itu
            // justru bentuk paling umum dari equivocation (isi sama, header
            // beda). Yang unik hanya posisinya di dalam satu block.
            $table->unique(['block_hash', 'position'], 'dwallet_replica_tx_position_unique');
        });

        Schema::create('dwallet_replica_quarantine', function (Blueprint $table) {
            $table->string('event_hash')->primary();
            $table->string('feed_id')->index();
            $table->string('kind');
            $table->string('waiting_for')->nullable()->index();
            $table->string('reason');
            $table->json('envelope');
            $table->unsignedBigInteger('received_at');
            $table->unsignedInteger('attempts')->default(1);

            // `waiting_for` di-index karena itulah kunci yang dipakai saat event
            // baru tiba: "siapa yang selama ini menunggu block_hash ini?".
            // Tanpa indeks, reprocess jadi pemindaian penuh tiap event masuk —
            // dan quarantine justru menumpuk paling banyak saat catch-up, yaitu
            // saat event datang paling deras.
        });

        Schema::create('dwallet_directory_key_epochs', function (Blueprint $table) {
            $table->id();
            $table->string('pool_id')->index();
            $table->unsignedBigInteger('epoch');
            $table->string('issuer_id');
            $table->json('payload');
            $table->string('issuer_signature');
            // Kunci epoch dalam bentuk TERBUKA, hasil membuka amplop milik kita
            // sendiri. Null = epoch ini bukan untuk kita (kita menyimpan
            // event-nya supaya histori tetap utuh, tapi tak bisa membacanya).
            $table->string('epoch_key')->nullable();
            $table->unsignedBigInteger('received_at');

            $table->unique(['pool_id', 'epoch'], 'dwallet_directory_epoch_unique');
        });

        Schema::create('dwallet_memberships', function (Blueprint $table) {
            $table->id();
            $table->string('member_id')->index();
            $table->string('pool_id')->index();
            $table->string('member_identity_pubkey');
            $table->string('member_profile_hash');
            $table->json('endorsement_refs');
            $table->string('status');
            $table->unsignedBigInteger('valid_from');
            // Append-only, satu baris per PERUBAHAN status, bukan satu baris per
            // member yang ditimpa. `effective_sequence` yang menentukan baris
            // mana yang berlaku saat sebuah transaksi dinilai — suspension yang
            // terjadi hari ini tidak boleh membatalkan transaksi bulan lalu.
            $table->unsignedBigInteger('effective_sequence');
            $table->string('issuer_id');
            $table->json('payload');
            $table->string('issuer_signature');
            $table->unsignedBigInteger('recorded_at');
            $table->unsignedBigInteger('published_at')->nullable();

            $table->index(['member_id', 'effective_sequence'], 'dwallet_membership_at_sequence');
        });

        Schema::create('dwallet_endorsements', function (Blueprint $table) {
            $table->string('endorsement_id')->primary();
            $table->string('request_id')->index();
            $table->string('introducer_member_id')->index();
            $table->string('pool_id');
            $table->unsignedBigInteger('endorsed_at');
            $table->json('payload');
            $table->string('introducer_signature');

            // Satu introducer = satu endorsement per permintaan. Tanpa ini,
            // "dua introducer" bisa dipenuhi satu orang yang menandatangani dua
            // kali — bentuk Sybil paling murah yang ada, dan yang paling mudah
            // luput karena hitungannya memang menunjukkan angka dua.
            $table->unique(['request_id', 'introducer_member_id'], 'dwallet_endorsement_once_per_introducer');
        });

        Schema::create('dwallet_feed_cursors', function (Blueprint $table) {
            $table->string('feed_id')->primary();
            $table->unsignedBigInteger('last_event_at');
            $table->unsignedBigInteger('events_seen')->default(0);
            $table->unsignedBigInteger('last_checked_at')->nullable();

            // `last_event_at` = kapan node ini TERAKHIR MENDENGAR sesuatu di
            // topic ini. Freshness dihitung dari sini, bukan dari `created_at`
            // block: yang ingin dijawab adalah "apakah aku masih tersambung",
            // dan block lama yang baru sampai lewat catch-up menjawab ya.
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dwallet_feed_cursors');
        Schema::dropIfExists('dwallet_endorsements');
        Schema::dropIfExists('dwallet_memberships');
        Schema::dropIfExists('dwallet_directory_key_epochs');
        Schema::dropIfExists('dwallet_replica_quarantine');
        Schema::dropIfExists('dwallet_replica_transactions');
        Schema::dropIfExists('dwallet_replica_blocks');
    }
};
