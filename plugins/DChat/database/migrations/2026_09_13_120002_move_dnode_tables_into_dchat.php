<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/**
 * Isi tabel DNode dipindah, bukan dibuang: `dchat_package_jobs` juga catatan idempotensi
 * penerima, jadi riwayat yang hilang membuat kiriman lama bisa terpasang dua kali.
 *
 * Bersyarat karena instalasi baru dan suite test (`migrate:fresh`) tak pernah punya
 * tabel lamanya.
 */
return new class extends Migration
{
    public function up(): void
    {
        if (Schema::hasTable('dnode_jobs')) {
            DB::table('dnode_jobs')->orderBy('id')->chunk(200, function ($rows) {
                DB::table('dchat_package_jobs')->insertOrIgnore(
                    $rows->map(fn ($row) => collect((array) $row)->except('id')->all())->all()
                );
            });

            Schema::drop('dnode_jobs');
        }

        if (Schema::hasTable('dnode_auto_senders')) {
            DB::table('dnode_auto_senders')->orderBy('id')->chunk(200, function ($rows) {
                DB::table('dchat_auto_senders')->insertOrIgnore(
                    $rows->map(fn ($row) => collect((array) $row)->except('id')->all())->all()
                );
            });

            Schema::drop('dnode_auto_senders');
        }
    }

    public function down(): void
    {
        // Tabel asalnya milik paket yang sudah tak ada di pohon ini; membangunnya ulang
        // di sini berarti menyalin skema paket yang dicabut.
    }
};
