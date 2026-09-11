<?php

use App\Models\Project;
use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    /**
     * `name` sekarang bebas (label tampilan, boleh spasi/simbol apa pun — mis.
     * "Website https://bht.id"). `slug` adalah identitas teknis yang dipakai untuk
     * nama folder di disk & domain `.test` — dulu keduanya digabung jadi satu
     * kolom `name` yang dipaksa alpha_dash. Existing rows di-backfill slug = name
     * lama (yang memang sudah alpha_dash-safe).
     */
    public function up(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->string('slug')->nullable()->after('name');
        });

        Project::whereNull('slug')->get(['id', 'name'])->each(function (Project $project) {
            $project->update(['slug' => $project->name]);
        });

        Schema::table('projects', function (Blueprint $table) {
            $table->unique('slug');
        });
    }

    /**
     * Reverse the migrations.
     */
    public function down(): void
    {
        Schema::table('projects', function (Blueprint $table) {
            $table->dropUnique(['slug']);
            $table->dropColumn('slug');
        });
    }
};
