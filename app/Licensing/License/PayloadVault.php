<?php

namespace App\Licensing\License;

/**
 * Payload privat yang dipegang node ini. Core memakai kontrak ini dan bukan
 * modelnya langsung karena penyimpanan payload milik paket App Store, sementara
 * yang membacanya adalah jalur ingest feed yang wajib tetap ada walau paket itu
 * tak terpasang — lihat {@see NoPayloadVault}.
 */
interface PayloadVault
{
    /** @return array<string, LicensePayload> keyed by LicensePayload::commitment() */
    public function payloadsFor(string $licenseId): array;

    public function licenseIdForCommitment(string $commitment): ?string;
}
