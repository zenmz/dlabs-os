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
        Schema::table('project_processes', function (Blueprint $table) {
            $table->unsignedInteger('startsecs')->default(3)->after('priority');
            $table->unsignedInteger('startretries')->default(5)->after('startsecs');
            $table->string('stopsignal', 10)->default('TERM')->after('startretries');
            $table->unsignedInteger('stopwaitsecs')->default(10)->after('stopsignal');
            $table->unsignedInteger('numprocs')->default(1)->after('stopwaitsecs');
            $table->string('user')->nullable()->after('numprocs');
        });
    }

    /**
     * Reverse the migrations.
     */
    public function down(): void
    {
        Schema::table('project_processes', function (Blueprint $table) {
            $table->dropColumn(['startsecs', 'startretries', 'stopsignal', 'stopwaitsecs', 'numprocs', 'user']);
        });
    }
};
