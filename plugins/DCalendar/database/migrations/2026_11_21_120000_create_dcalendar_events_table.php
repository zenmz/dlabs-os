<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dcalendar_events', function (Blueprint $table) {
            $table->id();
            $table->uuid('uuid')->unique();
            $table->string('title');
            $table->text('notes')->nullable();
            $table->string('location')->nullable();
            $table->boolean('all_day')->default(false);
            $table->dateTime('starts_at')->nullable();
            $table->dateTime('ends_at')->nullable();
            $table->date('start_date')->nullable();
            $table->date('end_date')->nullable();
            $table->string('tzid', 64);
            $table->string('rrule')->nullable();
            $table->string('show_as', 8)->default('busy');
            $table->string('visibility', 8)->default('private');
            $table->string('project_provider')->nullable();
            $table->string('project_uid')->nullable();
            $table->string('project_creator')->nullable();
            $table->string('ics_uid')->nullable()->index();
            $table->timestamps();

            $table->index('starts_at');
            $table->index('start_date');
        });

        Schema::create('dcalendar_event_exceptions', function (Blueprint $table) {
            $table->id();
            $table->foreignId('event_id')->constrained('dcalendar_events')->cascadeOnDelete();
            $table->string('original_start', 32);
            $table->boolean('cancelled')->default(false);
            $table->string('title')->nullable();
            $table->text('notes')->nullable();
            $table->string('location')->nullable();
            $table->dateTime('starts_at')->nullable();
            $table->dateTime('ends_at')->nullable();
            $table->date('start_date')->nullable();
            $table->date('end_date')->nullable();
            $table->timestamps();

            $table->unique(['event_id', 'original_start']);
        });

        Schema::create('dcalendar_reminders', function (Blueprint $table) {
            $table->id();
            $table->foreignId('event_id')->constrained('dcalendar_events')->cascadeOnDelete();
            $table->integer('offset_minutes');

            $table->unique(['event_id', 'offset_minutes']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dcalendar_reminders');
        Schema::dropIfExists('dcalendar_event_exceptions');
        Schema::dropIfExists('dcalendar_events');
    }
};
