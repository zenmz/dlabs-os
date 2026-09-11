<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/**
 * Antrean ini menampung 3 cert type, dan tiap tipe punya field berbeda:
 * reseller butuh allowed_kinds/base_quota/agreement_hash, release-signer tak
 * butuh apa-apa, operational-signer cukup capabilities/quota. Kolom per-field
 * berarti 7 kolom yang kebanyakan selalu NULL.
 *
 * Tabel ini murni queue — satu-satunya query nyata adalah `where('request_id')`
 * dan `latest()`, tak pernah difilter/di-agregasi per field cert. Jadi tak ada
 * keuntungan query yang hilang dengan menyatukannya jadi satu bag JSON, dan
 * bentuknya jadi persis apa yang diterima `CertIssuanceCeremony::issue()`.
 *
 * PAYLOAD HTTP TETAP FLAT — hanya penyimpanan yang nested.
 */
return new class extends Migration
{
    public function up(): void
    {
        // Tiga langkah TERPISAH: SQLite membangun ulang tabel untuk tiap
        // perubahan struktur, jadi tambah-kolom dan hapus-kolom dalam satu
        // Blueprint bisa kehilangan data backfill di antaranya.
        Schema::table('dmarket_ops_signing_requests', function (Blueprint $table) {
            $table->json('cert_fields')->nullable()->after('holder_pubkey');
        });

        foreach (DB::table('dmarket_ops_signing_requests')->select('id', 'capabilities', 'quota')->cursor() as $row) {
            DB::table('dmarket_ops_signing_requests')->where('id', $row->id)->update([
                'cert_fields' => json_encode([
                    'capabilities' => $row->capabilities === null ? null : json_decode($row->capabilities, true),
                    'quota' => $row->quota === null ? null : (int) $row->quota,
                ]),
            ]);
        }

        Schema::table('dmarket_ops_signing_requests', function (Blueprint $table) {
            $table->dropColumn(['capabilities', 'quota']);
        });
    }

    public function down(): void
    {
        Schema::table('dmarket_ops_signing_requests', function (Blueprint $table) {
            $table->json('capabilities')->nullable()->after('holder_pubkey');
            $table->unsignedInteger('quota')->nullable()->after('capabilities');
        });

        foreach (DB::table('dmarket_ops_signing_requests')->select('id', 'cert_fields')->cursor() as $row) {
            $fields = $row->cert_fields === null ? [] : json_decode($row->cert_fields, true);
            DB::table('dmarket_ops_signing_requests')->where('id', $row->id)->update([
                'capabilities' => isset($fields['capabilities']) ? json_encode($fields['capabilities']) : null,
                'quota' => $fields['quota'] ?? null,
            ]);
        }

        Schema::table('dmarket_ops_signing_requests', function (Blueprint $table) {
            $table->dropColumn('cert_fields');
        });
    }
};
