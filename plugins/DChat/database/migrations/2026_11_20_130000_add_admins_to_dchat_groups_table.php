<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dchat_groups', function (Blueprint $table) {
            $table->json('admins')->nullable()->after('members');
        });
    }

    public function down(): void
    {
        Schema::table('dchat_groups', function (Blueprint $table) {
            $table->dropColumn('admins');
        });
    }
};
