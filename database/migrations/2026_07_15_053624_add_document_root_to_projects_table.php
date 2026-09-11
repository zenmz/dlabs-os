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
            $table->string('document_root')->nullable()->after('path');
            $table->boolean('ssl_enabled')->default(false)->after('document_root');
            $table->string('ssl_cert_path')->nullable()->after('ssl_enabled');
            $table->string('ssl_key_path')->nullable()->after('ssl_cert_path');
        });
    }

    /**
     * Reverse the migrations.
     */
    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->dropColumn(['document_root', 'ssl_enabled', 'ssl_cert_path', 'ssl_key_path']);
        });
    }
};
