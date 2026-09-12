<?php

namespace App\Licensing\License;

use App\Support\NullProjectDomainResolver;

/**
 * Implementasi bawaan {@see PayloadVault} untuk node yang tak menyimpan payload
 * privat apa pun — mengikuti pola {@see NullProjectDomainResolver}.
 *
 * Penyimpanan payload milik paket App Store (di sanalah lisensi diterima dan
 * disimpan), sementara yang membacanya adalah jalur ingest feed di core yang
 * wajib tetap hidup walau paket itu tak ada. Tanpa binding bawaan ini,
 * `EntitlementRefresher` tak bisa dibangun sama sekali di node seperti itu.
 *
 * Vault kosong menggeser entitlement ke arah AMAN: tanpa payload privat, `renew`
 * dan `migrate` tak terbaca (ADR-362), jadi lisensi tampak habis lebih awal —
 * bukan tampak hidup lebih lama.
 */
final class NoPayloadVault implements PayloadVault
{
    public function payloadsFor(string $licenseId): array
    {
        return [];
    }

    public function licenseIdForCommitment(string $commitment): ?string
    {
        return null;
    }
}
