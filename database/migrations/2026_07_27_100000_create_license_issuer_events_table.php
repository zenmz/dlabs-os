<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Content-addressed, append-only (App\Licensing\License\IssuerEvent). Tak ada
        // kolom "head" mutable — tip per issuer dihitung on-demand dari sequence tervalidasi.
        Schema::create('license_issuer_events', function (Blueprint $table) {
            $table->string('event_hash', 64)->primary();
            $table->unsignedTinyInteger('schema_version');
            $table->string('network_id');
            $table->string('event_id');
            $table->string('issuer_pubkey', 64)->index();
            $table->string('issuer_cert_id');
            $table->unsignedBigInteger('sequence');
            $table->string('prev_event_hash', 64)->nullable()->index();
            $table->unsignedBigInteger('issue_counter');
            $table->string('action');
            $table->string('license_commitment', 64);
            $table->string('replaces_commitment', 64)->nullable()->index();
            $table->unsignedBigInteger('issued_at');
            $table->json('authorization_refs');
            $table->text('signature');
            $table->string('status')->default('valid'); // valid|quarantined
            $table->json('missing_refs')->nullable();
            $table->timestamps();

            $table->index(['issuer_pubkey', 'sequence']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_issuer_events');
    }
};
