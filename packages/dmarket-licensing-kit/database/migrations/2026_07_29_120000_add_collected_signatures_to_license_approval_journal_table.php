<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // State akumulasi signature root ceremony antar impor lewat UI (belum ada
        // sebelumnya — CLI sign-share cuma print ke stdout, operator kumpulkan
        // manual jadi satu file sebelum aggregate-publish; UI butuh persist
        // parsial supaya counter m/N bisa naik tiap kali admin impor 1 signature).
        Schema::table('license_approval_journal', function (Blueprint $table) {
            $table->json('collected_signatures')->nullable()->after('event_hash');
        });
    }

    public function down(): void
    {
        Schema::table('license_approval_journal', function (Blueprint $table) {
            $table->dropColumn('collected_signatures');
        });
    }
};
