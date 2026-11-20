<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // One row per transfer on BOTH sides: sender tracker, receiver idempotency record (unique `job_id` covers at-least-once mailbox).
        Schema::create('dchat_package_jobs', function (Blueprint $table) {
            $table->id();
            $table->string('job_id', 64)->unique();
            $table->string('direction', 8);           // outbound | inbound
            $table->string('peer_endpoint_id', 64);
            $table->string('slug');
            $table->string('type', 8);                // plugin | widget
            $table->string('name')->nullable();
            $table->string('version')->nullable();
            $table->string('artifact_sha256', 64);
            // Sender side: the zip waits on its own disk until the offer is accepted.
            $table->string('artifact_path')->nullable();
            $table->unsignedBigInteger('size');
            $table->string('state', 16);              // offered|accepted|sent|installing|done|failed|declined|expired
            $table->text('reason')->nullable();
            $table->timestamp('offer_expires_at')->nullable();
            $table->timestamp('decided_at')->nullable();
            $table->timestamps();

            $table->index(['direction', 'state']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dchat_package_jobs');
    }
};
