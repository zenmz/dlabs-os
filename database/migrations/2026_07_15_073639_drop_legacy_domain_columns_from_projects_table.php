<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Idempotent: an earlier attempt failed midway (SQLite table rebuild is not fully atomic), so each step is checked first.
        $indexes = collect(DB::select("SELECT name FROM sqlite_master WHERE type='index' AND tbl_name='projects'"))
            ->pluck('name');

        if ($indexes->contains('projects_domain_unique')) {
            Schema::table('projects', fn (Blueprint $table) => $table->dropUnique('projects_domain_unique'));
        }
        if ($indexes->contains('projects_parent_id_label_unique')) {
            Schema::table('projects', fn (Blueprint $table) => $table->dropUnique('projects_parent_id_label_unique'));
        }

        $hasParentIdFk = collect(DB::select('PRAGMA foreign_key_list(projects)'))
            ->contains(fn ($fk) => $fk->from === 'parent_id');

        if ($hasParentIdFk) {
            Schema::table('projects', fn (Blueprint $table) => $table->dropForeign(['parent_id']));
        }

        $columnsToDrop = array_filter(
            ['domain', 'document_root', 'ssl_enabled', 'ssl_cert_path', 'ssl_key_path', 'parent_id', 'label'],
            fn ($column) => Schema::hasColumn('projects', $column)
        );

        if (! empty($columnsToDrop)) {
            Schema::table('projects', fn (Blueprint $table) => $table->dropColumn($columnsToDrop));
        }
    }

    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->string('domain')->nullable()->unique()->after('name');
            $table->string('document_root')->nullable();
            $table->boolean('ssl_enabled')->default(false);
            $table->string('ssl_cert_path')->nullable();
            $table->string('ssl_key_path')->nullable();
            $table->foreignId('parent_id')->nullable()->constrained('projects')->restrictOnDelete();
            $table->string('label')->nullable();
            $table->unique(['parent_id', 'label']);
        });
    }
};
