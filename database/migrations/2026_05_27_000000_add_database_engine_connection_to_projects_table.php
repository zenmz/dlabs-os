<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->string('db_engine')->default('mariadb')->after('php_version');
            $table->string('db_host')->nullable()->after('db_engine');
            $table->unsignedInteger('db_port')->nullable()->after('db_host');
        });

        DB::table('projects')
            ->whereNotNull('db_name')
            ->update([
                'db_engine' => 'mariadb',
                'db_host' => env('PROJECT_MYSQL_HOST', env('DB_HOST', '127.0.0.1')),
                'db_port' => (int) env('PROJECT_MYSQL_PORT', env('DB_PORT', 3306)),
            ]);
    }

    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->dropColumn(['db_engine', 'db_host', 'db_port']);
        });
    }
};
