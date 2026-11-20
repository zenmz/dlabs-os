<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dcalendar_reminder_deliveries', function (Blueprint $table) {
            $table->id();
            $table->foreignId('event_id')->constrained('dcalendar_events')->cascadeOnDelete();
            $table->string('occurrence_start', 32);
            $table->integer('offset_minutes');
            $table->dateTime('due_at');
            $table->dateTime('delivered_at')->nullable();
            $table->dateTime('dismissed_at')->nullable();
            $table->timestamps();

            $table->unique(['event_id', 'occurrence_start', 'offset_minutes'], 'dcalendar_reminder_deliveries_unique');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dcalendar_reminder_deliveries');
    }
};
