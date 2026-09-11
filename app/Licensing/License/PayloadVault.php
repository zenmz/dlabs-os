<?php

namespace App\Licensing\License;

/**
 * Payload privat yang dipegang node ini. Core memakai kontrak ini dan bukan
 * modelnya langsung karena penyimpanan payload milik penerbitan
 * (`packages/dmarket-licensing-kit/`), sementara yang butuh membacanya adalah
 * jalur ingest feed yang wajib tetap ada walau kit-nya tak dipakai.
 */
interface PayloadVault
{
    /** @return array<string, LicensePayload> keyed by LicensePayload::commitment() */
    public function payloadsFor(string $licenseId): array;

    public function licenseIdForCommitment(string $commitment): ?string;
}
