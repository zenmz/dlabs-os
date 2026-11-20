<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dcalendar_proposals', function (Blueprint $table) {
            $table->id();
            $table->string('corr_id', 100);
            $table->string('sender', 64);
            $table->string('project_provider', 64);
            $table->string('project_uid', 128);
            $table->string('project_creator', 64);
            $table->string('title');
            $table->unsignedInteger('duration_minutes');
            $table->json('candidates');
            $table->string('status', 16)->default('pending');
            $table->dateTime('chosen_start')->nullable();
            $table->foreignId('event_id')->nullable()->constrained('dcalendar_events')->nullOnDelete();
            $table->timestamps();

            $table->index('status');
            $table->unique(['sender', 'corr_id']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dcalendar_proposals');
    }
};
