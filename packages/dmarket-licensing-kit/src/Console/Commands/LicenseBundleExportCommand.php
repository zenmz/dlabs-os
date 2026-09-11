<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\License\LicensePayload;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleAssembler;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use Illuminate\Console\Command;

/** `license:bundle:export {license-id}` — tulis LicenseBundle (core) ke file JSON, file-based (BUKAN mailbox — Fase 4). */
class LicenseBundleExportCommand extends Command
{
    protected $signature = 'license:bundle:export {license-id} {--output=}';

    protected $description = 'Export LicenseBundle (chain+cert+governance) satu license_id ke file JSON';

    public function handle(LicenseBundleAssembler $assembler): int
    {
        $licenseId = $this->argument('license-id');

        $payloadsByCommitment = [];
        foreach (LicenseBundleVaultRecord::query()->where('license_id', $licenseId)->get() as $row) {
            $payload = LicensePayload::fromArray($row->payload);
            $payloadsByCommitment[$payload->commitment()] = $payload;
        }

        if ($payloadsByCommitment === []) {
            $this->error("Tak ada LicensePayload privat tersimpan lokal utk license_id {$licenseId} (license_bundle_vault kosong).");

            return self::FAILURE;
        }

        try {
            $bundle = $assembler->assemble($licenseId, $payloadsByCommitment);
        } catch (\Throwable $e) {
            $this->error("Gagal assemble bundle: {$e->getMessage()}");

            return self::FAILURE;
        }

        $output = $this->option('output') ?? storage_path("licensing/bundles/{$licenseId}.json");
        $dir = dirname($output);
        if (! is_dir($dir)) {
            @mkdir($dir, 0755, true);
        }

        $json = json_encode($bundle->toArray(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES);

        file_put_contents($output, $json);

        $this->info("LicenseBundle diexport ke: {$output}");

        return self::SUCCESS;
    }
}
