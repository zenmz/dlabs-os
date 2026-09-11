<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use DLabs\DMarketLicensingKit\Issuance\MigrationGuard;
use Illuminate\Foundation\Testing\RefreshDatabase;
use RuntimeException;
use Tests\TestCase;

/**
 * Unit-level `MigrationGuard::assertAllowed()` — policy-check murni anti-abuse
 * migrate (cooldown, batas per periode, kepemilikan cert). RefreshDatabase
 * tetap dipakai walau tak query DB, supaya konsisten kontrak Laravel
 * TestCase seluruh suite Issuance.
 */
class MigrationGuardTest extends TestCase
{
    use RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();

        config(['dmarket-licensing-kit.migration' => [
            'cooldown_hours' => 24,
            'max_per_period' => 3,
            'period_days' => 90,
        ]]);
    }

    public function test_cooldown_24_jam_belum_lewat_ditolak(): void
    {
        $guard = new MigrationGuard;
        $now = 100_000;
        $lastMigrateAt = $now - 3600; // 1 jam lalu, jauh di bawah cooldown 24 jam

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/[Cc]ooldown/');

        $guard->assertAllowed($lastMigrateAt, 0, 'reseller-1', 'reseller-1', $now);
    }

    public function test_migrasi_ke_4_dalam_90_hari_ditolak(): void
    {
        $guard = new MigrationGuard;
        $now = 100_000;

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/[Bb]atas migrasi/');

        // lastMigrateAt null (di luar cooldown) tapi migrateCountLast90Days sudah
        // mencapai max_per_period(3) -> migrasi ke-4 ditolak.
        $guard->assertAllowed(null, 3, 'reseller-1', 'reseller-1', $now);
    }

    public function test_requester_cert_beda_dari_issuer_asli_ditolak(): void
    {
        $guard = new MigrationGuard;
        $now = 100_000;

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/miliknya sendiri|sendiri/');

        $guard->assertAllowed(null, 0, 'reseller-lain', 'reseller-1', $now);
    }

    public function test_semua_syarat_terpenuhi_boleh_migrate(): void
    {
        $guard = new MigrationGuard;
        $now = 100_000;
        $lastMigrateAt = $now - (25 * 3600); // 25 jam lalu, sudah lewat cooldown 24 jam

        $guard->assertAllowed($lastMigrateAt, 2, 'reseller-1', 'reseller-1', $now);

        // Tak melempar exception apa pun -> lolos.
        $this->addToAssertionCount(1);
    }

    public function test_last_migrate_at_null_dan_count_nol_boleh_migrate(): void
    {
        $guard = new MigrationGuard;

        $guard->assertAllowed(null, 0, 'reseller-1', 'reseller-1', 100_000);

        $this->addToAssertionCount(1);
    }
}
