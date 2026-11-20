<?php

namespace Tests\Feature\Updater;

use App\Support\Updater\RepoInventory;
use App\Support\Updater\UpdatePolicy;
use App\Support\Updater\Updater;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/** The auto-update switch gates only the SCHEDULED path; the manual "Apply" button must still work. Updater is mocked. */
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

    public function test_scheduled_path_stops_when_switch_is_off(): void
    {
        app(UpdatePolicy::class)->setAutoEnabled(false);
        $jejak = $this->rekamPemanggilan();

        $this->artisan('update:apply --terjadwal')
            ->expectsOutputToContain('Automatic updates are disabled')
            ->assertSuccessful();

        $this->assertSame(0, $jejak->applyDipanggil);
    }

    public function test_manual_apply_bypasses_the_off_switch(): void
    {
        app(UpdatePolicy::class)->setAutoEnabled(false);
        $jejak = $this->rekamPemanggilan();

        $this->artisan('update:apply')->assertSuccessful();

        $this->assertSame(1, $jejak->applyDipanggil);
    }

    public function test_scheduled_path_runs_when_switch_is_on(): void
    {
        $jejak = $this->rekamPemanggilan();

        $this->artisan('update:apply --terjadwal')->assertSuccessful();

        $this->assertSame(1, $jejak->applyDipanggil);
    }
}
