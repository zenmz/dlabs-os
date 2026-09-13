<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dnode_admins', function (Blueprint $table) {
            // Baris `pending` belum memberi izin apa pun, jadi ia belum punya saat
            // pemberian — kolomnya harus boleh kosong sebelum permintaan bisa dicatat.
            $table->timestamp('granted_at')->nullable()->change();
            $table->string('state', 16)->default('accepted')->after('label');
            $table->string('nickname')->nullable()->after('label');
            $table->timestamp('requested_at')->nullable()->after('state');
            $table->timestamp('responded_at')->nullable()->after('requested_at');
        });

        // Baris yang sudah ada lahir dari jalur lama yang izinnya sudah diberikan;
        // default kolom hanya berlaku untuk baris baru di sebagian driver.
        DB::table('dnode_admins')->update(['state' => 'accepted']);

        Schema::table('dnode_nodes', function (Blueprint $table) {
            $table->string('state', 16)->default('pending')->after('nickname');
            $table->string('reason')->nullable()->after('state');
        });

        DB::table('dnode_nodes')->whereNotNull('adopted_at')->update(['state' => 'accepted']);
    }

    public function down(): void
    {
        Schema::table('dnode_admins', function (Blueprint $table) {
            $table->dropColumn(['state', 'nickname', 'requested_at', 'responded_at']);
        });

        Schema::table('dnode_nodes', function (Blueprint $table) {
            $table->dropColumn(['state', 'reason']);
        });
    }
};
