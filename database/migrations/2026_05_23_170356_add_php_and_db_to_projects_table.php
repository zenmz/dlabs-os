<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    /**
     * Run the migrations.
     */
    public function up(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->string('php_version')->default('8.5')->after('path');
            $table->string('db_name')->nullable()->after('php_version');
            $table->string('db_user')->nullable()->after('db_name');
            $table->string('db_password')->nullable()->after('db_user');
        });
    }

    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->dropColumn(['php_version', 'db_name', 'db_user', 'db_password']);
        });
    }
};
