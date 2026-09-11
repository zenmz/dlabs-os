<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // Forest governance PARALEL ke license_issuer_events (App\Licensing\Governance\AuthorityEvent).
        Schema::create('license_authority_events', function (Blueprint $table) {
            $table->string('event_hash', 64)->primary();
            $table->unsignedTinyInteger('schema_version');
            $table->string('network_id');
            $table->string('event_id');
            $table->string('action');
            $table->string('authority_id')->index(); // signer_cert_id ATAU "root:epoch{N}"
            $table->string('authority_pubkey', 64)->nullable();
            $table->unsignedBigInteger('authority_sequence');
            $table->string('prev_authority_hash', 64)->nullable()->index();
            $table->json('payload');
            $table->unsignedInteger('root_epoch');
            $table->text('signature')->nullable(); // signer-authored
            $table->json('root_signatures')->nullable(); // root-authored (threshold)
            $table->string('status')->default('valid'); // valid|quarantined
            $table->json('missing_refs')->nullable();
            $table->timestamps();

            $table->index(['authority_id', 'authority_sequence']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('license_authority_events');
    }
};
