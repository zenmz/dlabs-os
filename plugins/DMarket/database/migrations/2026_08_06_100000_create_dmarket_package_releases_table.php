<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        // MarketStore forest — PackageRelease publisher-signed (App\Plugins\DMarket\Package\PackageRelease).
        // Content-addressed via contentHash(). Append-only: versi baru = baris baru,
        // penarikan = baris di dmarket_package_withdrawals (bukan update/delete di sini).
        Schema::create('dmarket_package_releases', function (Blueprint $table) {
            $table->string('content_hash', 64)->primary();
            $table->unsignedTinyInteger('schema_version');
            $table->string('network_id');
            $table->string('release_id');
            $table->string('product_id');
            $table->string('version');
            $table->string('artifact_hash', 64);
            $table->unsignedBigInteger('artifact_size');
            $table->string('artifact_format');
            $table->string('platform');
            $table->string('min_kernel');
            $table->string('max_kernel')->nullable();
            $table->string('manifest_hash', 64);
            $table->string('source_protection');
            $table->string('release_signer_cert_id');
            $table->unsignedBigInteger('issued_at');
            $table->text('signature');
            $table->string('verify_status')->default('quarantined'); // valid|quarantined
            $table->json('missing_refs')->nullable();
            $table->timestamps();

            $table->index(['product_id', 'verify_status']);
            $table->index('release_id');
            $table->index('artifact_hash');
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('dmarket_package_releases');
    }
};
