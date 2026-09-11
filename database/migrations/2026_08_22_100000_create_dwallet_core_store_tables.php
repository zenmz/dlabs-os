<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Store sisi-VERIFIKASI DWallet — dipakai setiap node, bukan cuma penerbit
 * (jurnal penerbitan hidup di `packages/dwallet-issuer-kit/`). Letaknya di
 * migrasi root mengikuti preseden licensing: `license_issuer_events` dkk. di
 * sini, `license_approval_journal` di package.
 *
 * Seluruh kolom nilai bertipe **INTEGER**, tak ada satu pun `float`/`decimal`.
 * SQLite INTEGER 63-bit; 1 ton emas = 10^9 mg, jadi kapasitasnya jauh di atas
 * kebutuhan. Kolom pecahan di sini akan membatalkan seluruh penjagaan integer
 * di lapisan PHP dalam satu langkah, dan gejalanya cuma selisih satu miligram
 * yang muncul jauh dari tempat ia lahir.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dwallet_accounts', function (Blueprint $table) {
            $table->string('account_id')->primary();
            $table->string('pool_id')->index();
            $table->string('member_id')->index();
            $table->string('status')->default('active');
            $table->unsignedBigInteger('account_seq')->default(0);
            $table->unsignedBigInteger('total_credits_fine_mg')->default(0);
            $table->unsignedBigInteger('total_debits_fine_mg')->default(0);
            $table->unsignedBigInteger('active_locks_fine_mg')->default(0);
            $table->timestamps();
        });

        Schema::create('dwallet_bindings', function (Blueprint $table) {
            $table->string('binding_id')->primary();
            $table->string('account_id')->index();
            $table->string('member_id')->index();
            $table->string('pool_id');
            $table->string('wallet_master_pubkey');
            $table->string('active_spend_pubkey')->unique();
            $table->unsignedInteger('key_version');
            $table->string('recovery_policy_ref');
            $table->string('status');
            // Sequence ledger saat status ini mulai berlaku. Ada di sini, bukan
            // cuma `updated_at`, karena keabsahan sebuah transaksi dinilai dari
            // status pada SEQUENCE TRANSAKSI ITU — bukan status hari ini
            // (invariant #4: commit historis tidak menjadi invalid). Tanpa kolom
            // ini, transaksi lama yang sah berhenti sah begitu pemiliknya keluar
            // dari pool, dan node yang memeriksa ulang chain lama akan menolak
            // block yang dulu diterimanya sendiri.
            $table->unsignedBigInteger('effective_sequence')->default(0);
            $table->unsignedBigInteger('published_at')->nullable();
            $table->json('payload');
            $table->string('issuer_signature');
            $table->timestamps();

            // `active_spend_pubkey` UNIQUE menegakkan "spend key belum dipakai
            // account lain" (validasi issuer §6) di DB, bukan cuma di kode:
            // pemeriksaan di kode punya celah balapan antara "cek" dan "tulis",
            // dan celah itu justru terbuka saat dua registrasi datang bersamaan.
            // Berlaku juga untuk key yang sudah `retired` — key lama tak pernah
            // boleh dipakai ulang, termasuk oleh pemiliknya sendiri.
        });

        Schema::create('dwallet_directory_events', function (Blueprint $table) {
            $table->id();
            $table->string('event_type')->index();
            $table->string('account_id')->index();
            $table->string('subject_ref')->nullable();
            $table->json('payload');
            $table->string('signature')->nullable();
            $table->unsignedBigInteger('recorded_at');

            // Histori directory TIDAK boleh dihapus (invariant #8) — tabel ini
            // append-only secara konvensi, dan tak punya kolom `deleted_at`
            // supaya tak ada jalur soft-delete yang tergoda dipakai.
        });

        Schema::create('dwallet_recovery_policies', function (Blueprint $table) {
            $table->string('policy_id')->primary();
            $table->string('account_id')->index();
            $table->unsignedInteger('version');
            $table->boolean('recovery_key_enrolled');
            $table->unsignedInteger('guardian_quorum');
            $table->json('payload');
            $table->string('member_signature');
            $table->string('issuer_signature');
            $table->timestamps();
        });

        Schema::create('dwallet_second_factor_devices', function (Blueprint $table) {
            $table->string('device_id')->primary();
            $table->string('account_id')->index();
            $table->string('public_key');
            $table->unsignedBigInteger('registered_at');
            $table->string('registration_signature');
        });

        Schema::create('dwallet_notice_channels', function (Blueprint $table) {
            $table->string('channel_id')->primary();
            $table->string('account_id')->index();
            $table->string('channel_type');
            $table->string('destination_ref');
            $table->unsignedBigInteger('registered_at');
            $table->string('registration_signature');
        });

        Schema::create('dwallet_freeze_requests', function (Blueprint $table) {
            $table->string('request_id')->primary();
            $table->string('account_id')->index();
            $table->string('initiated_by');
            $table->string('guardian_member_id')->nullable();
            $table->string('status');
            $table->text('reason')->nullable();
            $table->json('payload');
            $table->string('authorizing_signature');
            $table->unsignedBigInteger('requested_at');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dwallet_freeze_requests');
        Schema::dropIfExists('dwallet_notice_channels');
        Schema::dropIfExists('dwallet_second_factor_devices');
        Schema::dropIfExists('dwallet_recovery_policies');
        Schema::dropIfExists('dwallet_directory_events');
        Schema::dropIfExists('dwallet_bindings');
        Schema::dropIfExists('dwallet_accounts');
    }
};
