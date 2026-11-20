<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/** DNode table contents are moved, not dropped: `dchat_package_jobs` is the receiver's idempotency record. Conditional because fresh installs lack the old tables. */
return new class extends Migration
{
    public function up(): void
    {
        if (Schema::hasTable('dnode_jobs')) {
            DB::table('dnode_jobs')->orderBy('id')->chunk(200, function ($rows) {
                DB::table('dchat_package_jobs')->insertOrIgnore(
                    $rows->map(fn ($row) => collect((array) $row)->except('id')->all())->all()
                );
            });

            Schema::drop('dnode_jobs');
        }

        if (Schema::hasTable('dnode_auto_senders')) {
            DB::table('dnode_auto_senders')->orderBy('id')->chunk(200, function ($rows) {
                DB::table('dchat_auto_senders')->insertOrIgnore(
                    $rows->map(fn ($row) => collect((array) $row)->except('id')->all())->all()
                );
            });

            Schema::drop('dnode_auto_senders');
        }
    }

    public function down(): void
    {
        // The source tables belonged to a package no longer in the tree; rebuilding them here would copy a removed package's schema.
    }
};
