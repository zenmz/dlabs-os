<?php

namespace Tests\Feature\Console;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class LicenseGateCheckCommandTest extends TestCase
{
    use RefreshDatabase;

    public function test_license_gate_check_shows_readiness_table(): void
    {
        $this->artisan('license:gate-check')
            ->expectsOutputToContain('CORE LICENSE GATE READINESS DIAGNOSTICS')
            ->expectsOutputToContain('Core Gate Status')
            ->expectsOutputToContain('TRIAL STATUS')
            ->expectsOutputToContain('RESTRICTED SHELL SIMULATION')
            ->assertSuccessful();
    }

    public function test_license_gate_check_with_simulate_option(): void
    {
        $this->artisan('license:gate-check', ['--simulate' => true])
            ->expectsOutputToContain('Recovery Surfaces:')
            ->expectsOutputToContain('Closed Surfaces:')
            ->assertSuccessful();
    }
}
