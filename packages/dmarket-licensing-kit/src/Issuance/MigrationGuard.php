<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use RuntimeException;

/**
 * Aturan anti-abuse migrate (Fase 3, Langkah 2 poin 7) — policy-check murni,
 * TIDAK query apa pun sendiri. Pemanggil (`LicenseIssuanceService::migrate()`)
 * yang menghitung `$lastMigrateAt`/`$migrateCountLast90Days` dari chain
 * events yang sudah dia baca.
 */
final class MigrationGuard
{
    public function assertAllowed(
        ?int $lastMigrateAt,
        int $migrateCountLast90Days,
        string $requesterCertId,
        string $originalIssuerCertId,
        int $now,
    ): void {
        if ($requesterCertId !== $originalIssuerCertId) {
            throw new RuntimeException('Reseller hanya boleh migrate lisensi yang diterbitkan cert-nya sendiri (issue awal).');
        }

        $cooldownHours = (int) config('dmarket-licensing-kit.migration.cooldown_hours', 24);
        if ($lastMigrateAt !== null && ($now - $lastMigrateAt) < $cooldownHours * 3600) {
            $remaining = ($cooldownHours * 3600) - ($now - $lastMigrateAt);
            throw new RuntimeException("Cooldown migrate {$cooldownHours} jam belum lewat — coba lagi dalam {$remaining} detik.");
        }

        $maxPerPeriod = (int) config('dmarket-licensing-kit.migration.max_per_period', 3);
        $periodDays = (int) config('dmarket-licensing-kit.migration.period_days', 90);
        if ($migrateCountLast90Days >= $maxPerPeriod) {
            throw new RuntimeException("Batas migrasi ({$maxPerPeriod}x per {$periodDays} hari) tercapai — butuh eskalasi admin, bukan migrate mandiri lagi.");
        }
    }
}
