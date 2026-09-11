<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Support\Facades\DB;

return new class extends Migration
{
    public function up(): void
    {
        DB::transaction(function () {
            $subdomains = DB::table('subdomains')->get();

            foreach ($subdomains as $sub) {
                $parent = DB::table('projects')->find($sub->project_id);
                if (!$parent) {
                    continue;
                }

                $baseName = $parent->name . '-' . $sub->label;
                $name     = $baseName;
                $i        = 2;
                while (DB::table('projects')->where('name', $name)->exists()) {
                    $name = $baseName . '-' . $i++;
                }

                DB::table('projects')->insert([
                    'parent_id'    => $sub->project_id,
                    'label'        => $sub->label,
                    'name'         => $name,
                    'domain'       => $sub->domain,
                    'path'         => $sub->path,
                    'php_version'  => $sub->php_version,
                    'db_engine'    => 'mariadb',
                    'redis_enabled' => 0,
                    'created_at'   => $sub->created_at,
                    'updated_at'   => $sub->updated_at,
                ]);
            }
        });
    }

    public function down(): void
    {
        DB::table('projects')->whereNotNull('parent_id')->delete();
    }
};
