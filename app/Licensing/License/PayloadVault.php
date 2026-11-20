<?php

namespace App\Licensing\License;

/** Private payloads held by this node; a contract so ingest works when the App Store package is absent (see NoPayloadVault). */
interface PayloadVault
{
    /** @return array<string, LicensePayload> keyed by LicensePayload::commitment() */
    public function payloadsFor(string $licenseId): array;

    public function licenseIdForCommitment(string $commitment): ?string;
}
