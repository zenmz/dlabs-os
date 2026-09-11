<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->foreignId('parent_id')->nullable()->after('id')
                ->constrained('projects')->restrictOnDelete();
            $table->string('label')->nullable()->after('parent_id');
            $table->unique(['parent_id', 'label']);
        });
    }

    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->dropUnique(['parent_id', 'label']);
            $table->dropForeign(['parent_id']);
            $table->dropColumn(['parent_id', 'label']);
        });
    }
};
