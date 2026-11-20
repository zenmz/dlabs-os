<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('dchat_groups', function (Blueprint $table) {
            $table->id();
            $table->string('owner_endpoint_id', 64);
            $table->string('topic', 64);
            $table->string('gid', 64);
            $table->string('title', 120);
            $table->json('members');
            $table->text('keys');
            $table->unsignedBigInteger('created_ms')->default(0);
            $table->unsignedBigInteger('updated_ms')->default(0);
            $table->timestamps();

            $table->unique(['owner_endpoint_id', 'topic']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dchat_groups');
    }
};
