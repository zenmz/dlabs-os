<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

/**
 * Izin tahan lama ("pengelola") diganti keputusan per-kiriman.
 *
 * Baris `dnode_admins` yang berstatus `accepted` TIDAK dipindahkan jadi pengirim
 * tepercaya: artinya berbeda. Yang lama berarti "boleh memasang setelah ditanya",
 * yang baru berarti "memasang tanpa ditanya" — menerjemahkannya otomatis justru
 * melonggarkan izin yang pernah diberikan.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dnode_auto_senders', function (Blueprint $table) {
            $table->id();
            $table->string('endpoint_id', 64)->unique();
            $table->string('label')->nullable();
            $table->timestamp('enabled_at');
            $table->timestamps();
        });

        Schema::table('dnode_jobs', function (Blueprint $table) {
            // Sisi pengirim: zip menunggu di disk sendiri sampai tawaran diterima —
            // byte baru berpindah sesudah ada keputusan.
            $table->string('artifact_path')->nullable()->after('artifact_sha256');
            $table->timestamp('offer_expires_at')->nullable()->after('reason');
            $table->timestamp('decided_at')->nullable()->after('offer_expires_at');
        });

        Schema::dropIfExists('dnode_admins');
        Schema::dropIfExists('dnode_nodes');
    }

    public function down(): void
    {
        Schema::table('dnode_jobs', function (Blueprint $table) {
            $table->dropColumn(['artifact_path', 'offer_expires_at', 'decided_at']);
        });

        Schema::dropIfExists('dnode_auto_senders');
    }
};
