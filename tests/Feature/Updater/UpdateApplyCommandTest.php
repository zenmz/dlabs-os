<?php

namespace Tests\Feature\Updater;

use App\Support\Updater\RepoInventory;
use App\Support\Updater\UpdatePolicy;
use App\Support\Updater\Updater;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * Saklar pembaruan otomatis hanya menggerbang jalur TERJADWAL. Kalau ia juga menggerbang
 * pemanggilan tangan, tombol "Terapkan" di layar akan diam-diam tak melakukan apa pun —
 * dan itu kebalikan dari yang diminta saklar ini.
 *
 * `Updater` diganti tiruan: yang diuji keputusan perintahnya, dan `Updater` sungguhan akan
 * menarik 21 repo mesin ini ke dalam tes.
 */
class UpdateApplyCommandTest extends TestCase
{
    use RefreshDatabase;

    private function rekamPemanggilan(): object
    {
        $jejak = new class
        {
            public int $applyDipanggil = 0;
        };

        $this->app->bind(Updater::class, fn () => new class($jejak) extends Updater
        {
            public function __construct(private readonly object $jejak)
            {
                parent::__construct(new RepoInventory);
            }

            public function apply(?string $only = null, bool $dryRun = false, bool $rebuild = true): array
            {
                $this->jejak->applyDipanggil++;

                return ['repos' => [], 'changed' => [], 'rebuild' => null];
            }
        });

        return $jejak;
    }

    public function test_jalur_terjadwal_berhenti_saat_saklar_mati(): void
    {
        app(UpdatePolicy::class)->setAutoEnabled(false);
        $jejak = $this->rekamPemanggilan();

        $this->artisan('update:apply --terjadwal')
            ->expectsOutputToContain('Automatic updates are disabled')
            ->assertSuccessful();

        $this->assertSame(0, $jejak->applyDipanggil);
    }

    public function test_penerapan_tangan_melewati_saklar_yang_mati(): void
    {
        app(UpdatePolicy::class)->setAutoEnabled(false);
        $jejak = $this->rekamPemanggilan();

        $this->artisan('update:apply')->assertSuccessful();

        $this->assertSame(1, $jejak->applyDipanggil);
    }

    public function test_jalur_terjadwal_jalan_saat_saklar_menyala(): void
    {
        $jejak = $this->rekamPemanggilan();

        $this->artisan('update:apply --terjadwal')->assertSuccessful();

        $this->assertSame(1, $jejak->applyDipanggil);
    }
}
