<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use PHPUnit\Framework\MockObject\MockObject;
use RuntimeException;
use Tests\TestCase;

/** The daemon list for the image must stay derived from discover(), never a hand-kept copy. */
class DaemonBuildCommandTest extends TestCase
{
    /** @return MockObject&DaemonManager */
    private function manajer(array $discovered, array $hasilBuild = [])
    {
        $m = $this->createPartialMock(DaemonManager::class, ['discover', 'build']);
        $m->method('discover')->willReturn($discovered);
        $m->method('build')->willReturnCallback(
            fn (string $slug) => $hasilBuild[$slug] ?? true
        );
        $this->app->instance(DaemonManager::class, $m);

        return $m;
    }

    public function test_builds_every_slug_declared_by_manifests(): void
    {
        $this->manajer([
            'p2p' => ['build' => ['cargo build --release']],
            'metricsd' => ['build' => ['go build .']],
            'aichatd' => ['build' => ['python3 -m venv .venv']],
        ]);

        $this->artisan('daemon:build')
            ->expectsOutputToContain('p2p')
            ->expectsOutputToContain('metricsd')
            ->expectsOutputToContain('aichatd')
            ->assertSuccessful();
    }

    public function test_unit_without_build_step_is_reported_skipped_not_failed(): void
    {
        // Oneshot units have no artifact to build; treating that as an error would fail the whole image build.
        $this->manajer(
            ['dproject-oneshot' => ['program' => ['php', 'artisan', 'x']]],
            ['dproject-oneshot' => false],
        );

        $this->artisan('daemon:build')
            ->expectsOutputToContain('skipped')
            ->assertSuccessful();
    }

    public function test_undeclared_slug_is_rejected(): void
    {
        $this->manajer(['p2p' => ['build' => ['cargo build --release']]]);

        $this->artisan('daemon:build', ['--slug' => ['tak-ada']])
            ->expectsOutputToContain('tak-ada')
            ->assertFailed();
    }

    public function test_failed_build_stops_the_command(): void
    {
        $m = $this->createPartialMock(DaemonManager::class, ['discover', 'build']);
        $m->method('discover')->willReturn(['p2p' => ['build' => ['cargo build --release']]]);
        $m->method('build')->willThrowException(new RuntimeException('Build daemon "p2p" failed'));
        $this->app->instance(DaemonManager::class, $m);

        $this->artisan('daemon:build')
            ->expectsOutputToContain('failed')
            ->assertFailed();
    }
}
