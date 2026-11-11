<?php

namespace Tests\Feature\Console;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class LicenseGateCheckCommandTest extends TestCase
{
    use RefreshDatabase;

    public function test_license_gate_check_menampilkan_tabel_kesiapan(): void
    {
        $this->artisan('license:gate-check')
            ->expectsOutputToContain('DIAGNOSTIK KESIAPAN GERBANG LISENSI CORE')
            ->expectsOutputToContain('Status Gerbang Core Gate')
            ->expectsOutputToContain('STATUS MASA COBA (TRIAL)')
            ->expectsOutputToContain('SIMULASI RESTRICTED SHELL')
            ->assertSuccessful();
    }

    public function test_license_gate_check_dengan_opsi_simulate(): void
    {
        $this->artisan('license:gate-check', ['--simulate' => true])
            ->expectsOutputToContain('Permukaan Pemulihan:')
            ->expectsOutputToContain('Permukaan Tertutup:')
            ->assertSuccessful();
    }
}
