<?php

namespace Tests\Feature\Licensing\Runtime;

use App\Licensing\Runtime\LicenseService;
use App\Licensing\Runtime\Trial\TrialService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * Penjaga konfigurasi, bukan penjaga logika: `TrialServiceTest` sudah menguji mesin masa
 * coba dengan produk uji + config yang di-override, jadi ia BUTA terhadap `config/licensing.php`
 * yang sungguhan. Justru di situ letak bahayanya.
 *
 * Yang dijaga di sini: `dlabsos-core` benar-benar punya jatah masa coba di config nyata.
 * Kalau jatahnya nol, menyalakan `licensing.core_gate` pada
 * instalasi tanpa entitlement melempar pemiliknya ke restricted shell SEKETIKA — gerbang
 * menutup di request pertama, tanpa bantalan sehari pun. Itu satu-satunya kegagalan di repo
 * ini yang bisa mengunci pemilik dari desktopnya sendiri, dan ia lahir dari satu baris config
 * yang hilang, bukan dari cacat kode.
 *
 * Test ini TIDAK menyatakan pendapat soal kapan gerbangnya dinyalakan (lihat
 * `docs/00-reference/60-licensing/README.md`) — ia cuma memastikan kalau dinyalakan, ada bantalannya.
 */
class CoreTrialConfigTest extends TestCase
{
    use RefreshDatabase;

    private const CORE = 'dlabsos-core';

    public function test_core_punya_jatah_masa_coba_di_config_nyata(): void
    {
        $days = $this->app->make(TrialService::class)->trialDaysFor(self::CORE);

        $this->assertGreaterThan(
            0,
            $days,
            'dlabsos-core tanpa jatah trial: menyalakan core_gate akan mengunci pemilik seketika.'
        );
        $this->assertLessThanOrEqual(TrialService::MAX_TRIAL_DAYS, $days);
    }

    public function test_gerbang_core_melepas_lewat_masa_coba_saat_belum_ada_entitlement(): void
    {
        // Instalasi baru: nol entitlement, nol baris trial — persis keadaan mesin mana pun
        // pada detik `core_gate` dinyalakan.
        $decision = $this->app->make(LicenseService::class)->require(self::CORE);

        $this->assertTrue($decision->allowed, 'core ditolak padahal masa coba semestinya melepas');
        $this->assertSame('trial', $decision->status);
        $this->assertDatabaseCount('license_trials', 1);
    }
}
