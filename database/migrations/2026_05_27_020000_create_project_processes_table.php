<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('project_processes', function (Blueprint $table) {
            $table->id();
            $table->foreignId('project_id')->constrained()->cascadeOnDelete();
            $table->string('name');
            $table->text('command');
            $table->string('directory')->nullable();
            $table->json('environment')->nullable();
            $table->boolean('enabled')->default(true);
            $table->boolean('autostart')->default(false);
            $table->boolean('autorestart')->default(true);
            $table->unsignedInteger('priority')->default(999);
            $table->timestamps();

            $table->unique(['project_id', 'name']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('project_processes');
    }
};
