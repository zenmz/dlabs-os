<?php

namespace App\Plugins\DMarket\Order;

use App\Licensing\License\LicensePayload;
use App\Licensing\License\PayloadVault;
use App\Plugins\DMarket\Order\Models\LicenseBundleVaultRecord;

final class VaultPayloads implements PayloadVault
{
    /** @return array<string, LicensePayload> */
    public function payloadsFor(string $licenseId): array
    {
        $payloads = [];

        foreach (LicenseBundleVaultRecord::query()->where('license_id', $licenseId)->get() as $row) {
            $payloads[$row->license_commitment] = LicensePayload::fromArray($row->payload);
        }

        return $payloads;
    }

    public function licenseIdForCommitment(string $commitment): ?string
    {
        return LicenseBundleVaultRecord::query()->whereKey($commitment)->value('license_id');
    }
}
