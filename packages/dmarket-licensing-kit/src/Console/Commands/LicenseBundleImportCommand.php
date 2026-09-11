<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\License\LicenseBundle;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleImporter;
use Illuminate\Console\Command;

/**
 * `license:bundle:import {file}` — verifikasi+ingest LicenseBundle 100%
 * OFFLINE (lihat `LicenseBundleImporter`, TANPA `P2pService`). Satu-satunya
 * command yang device buyer (bukan operator) boleh jalankan (00-overview.md).
 */
class LicenseBundleImportCommand extends Command
{
    protected $signature = 'license:bundle:import {file}';

    protected $description = 'Import+verifikasi LicenseBundle dari file JSON (offline, tanpa P2pService)';

    public function handle(LicenseBundleImporter $importer): int
    {
        $file = $this->argument('file');
        if (! is_file($file)) {
            $this->error("File tidak ditemukan: {$file}");

            return self::FAILURE;
        }

        $data = json_decode((string) file_get_contents($file), true);
        if (! is_array($data)) {
            $this->error("File bukan JSON valid: {$file}");

            return self::FAILURE;
        }

        $bundle = LicenseBundle::fromArray($data);

        try {
            $entitlement = $importer->import($bundle, time());
        } catch (\Throwable $e) {
            $this->error("Gagal import bundle: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Bundle diimport. Entitlement: state={$entitlement->state->value} license_id={$entitlement->licenseId} product_id={$entitlement->productId}");

        return self::SUCCESS;
    }
}
