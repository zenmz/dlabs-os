<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('dchat_groups', function (Blueprint $table) {
            $table->text('avatar')->nullable()->after('admins');
            $table->unsignedBigInteger('key_rotated_ms')->default(0)->after('keys');
        });
    }

    public function down(): void
    {
        Schema::table('dchat_groups', function (Blueprint $table) {
            $table->dropColumn(['avatar', 'key_rotated_ms']);
        });
    }
};
