<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Licensing\License\LicenseBundle;
use App\Plugins\DMarket\Order\LicenseBundleImporter;
use Illuminate\Console\Command;

/** `license:bundle:import {file}` — fully offline LicenseBundle verify+ingest; the only command a buyer device may run. */
class LicenseBundleImportCommand extends Command
{
    protected $signature = 'license:bundle:import {file}';

    protected $description = 'Import and verify a LicenseBundle from a JSON file (offline, no P2pService)';

    public function handle(LicenseBundleImporter $importer): int
    {
        $file = $this->argument('file');
        if (! is_file($file)) {
            $this->error("File not found: {$file}");

            return self::FAILURE;
        }

        $data = json_decode((string) file_get_contents($file), true);
        if (! is_array($data)) {
            $this->error("File is not valid JSON: {$file}");

            return self::FAILURE;
        }

        $bundle = LicenseBundle::fromArray($data);

        try {
            $entitlement = $importer->import($bundle, time());
        } catch (\Throwable $e) {
            $this->error("Bundle import failed: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Bundle imported. Entitlement: state={$entitlement->state->value} license_id={$entitlement->licenseId} product_id={$entitlement->productId}");

        return self::SUCCESS;
    }
}
