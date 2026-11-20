<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Senders whose transfers install without asking; filled only from this machine (`dchat:auto-accept`).
        Schema::create('dchat_auto_senders', function (Blueprint $table) {
            $table->id();
            $table->string('endpoint_id', 64)->unique();
            $table->string('label')->nullable();
            $table->timestamp('enabled_at');
            $table->timestamps();
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dchat_auto_senders');
    }
};
