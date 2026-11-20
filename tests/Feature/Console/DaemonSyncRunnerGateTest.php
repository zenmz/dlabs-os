<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use Illuminate\Support\Facades\Http;
use PHPUnit\Framework\MockObject\MockObject;
use RuntimeException;
use Tests\TestCase;

/** A daemon handed over to drunner must never get a plist from sync(), or a second copy would start. */
class DaemonSyncRunnerGateTest extends TestCase
{
    protected function setUp(): void
    {
        parent::setUp();

        // This whole class tests the plist gate, and Windows has no launchd: sync() stops there
        // after the build. Skipped, NOT loosened — the gate stays fully guarded on macOS, the only
        // platform where it can go wrong.
        if (PHP_OS_FAMILY === 'Windows') {
            $this->markTestSkipped('The plist gate is launchd-specific; Windows has no equivalent.');
        }
    }

    private function tokenPalsu(string $isi = 'token-uji'): string
    {
        $path = sys_get_temp_dir().'/drunner-uji-token-'.getmypid();
        file_put_contents($path, $isi);
        config(['services.drunner.token_path' => $path]);

        return $path;
    }

    /** @return MockObject&DaemonManager */
    private function manajer(array $discovered)
    {
        $m = $this->createPartialMock(DaemonManager::class, [
            'discover', 'build', 'renderPlist', 'bootstrap', 'installedPlistSlugs',
        ]);
        $m->method('discover')->willReturn($discovered);
        $m->method('installedPlistSlugs')->willReturn([]);

        return $m;
    }

    public function test_slug_held_by_runner_never_reaches_plist(): void
    {
        $this->tokenPalsu();
        Http::fake([config('services.drunner.url').'/units' => Http::response([
            'unit' => [
                ['slug' => 'metrics', 'dikelola' => true],
                ['slug' => 'p2p', 'dikelola' => false],
            ],
        ]), config('services.drunner.url').'/reload' => Http::response('')]);

        $m = $this->manajer(['metrics' => ['program' => ['x']], 'p2p' => ['program' => ['y']]]);

        // Build still runs for both: the artifact must exist for runner units.
        $m->expects($this->exactly(2))->method('build')->willReturn(false);

        $m->expects($this->once())->method('renderPlist')
            ->with('p2p', $this->anything(), $this->anything())
            ->willReturn(['path' => '/x', 'changed' => false]);
        $m->expects($this->once())->method('bootstrap')->with('p2p', $this->anything());

        $ringkas = $m->sync();

        $this->assertStringContainsString('plist skipped', $ringkas['metrics']);
        $this->assertStringNotContainsString('plist skipped', $ringkas['p2p']);
    }

    // The order is under test: a freshly installed package is unknown to the runner until it reloads manifests.
    public function test_runner_is_told_to_reload_before_being_asked_who_holds_what(): void
    {
        $this->tokenPalsu();
        $urutan = [];
        Http::fake(function ($request) use (&$urutan) {
            $urutan[] = $request->method().' '.parse_url($request->url(), PHP_URL_PATH);

            return Http::response(['unit' => [['slug' => 'barusan-dipasang', 'dikelola' => true]]]);
        });

        $m = $this->manajer(['barusan-dipasang' => ['program' => ['x']]]);
        $m->method('build')->willReturn(true);
        $m->expects($this->never())->method('renderPlist');

        $ringkas = $m->sync();

        $this->assertSame(['POST /reload', 'GET /units'], $urutan);
        $this->assertStringContainsString('plist skipped', $ringkas['barusan-dipasang']);
        // Build still runs: the artifact must exist before the runner starts it.
        $this->assertStringContainsString('built', $ringkas['barusan-dipasang']);
    }

    public function test_runner_installed_but_silent_stops_sync(): void
    {
        $this->tokenPalsu();
        Http::fake([config('services.drunner.url').'/*' => Http::response('', 500)]);

        $m = $this->manajer(['metrics' => ['program' => ['x']]]);
        $m->method('build')->willReturn(false);
        $m->expects($this->never())->method('renderPlist');

        // Silently continuing is exactly the danger this gate closes.
        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/abaikan-runner/');
        $m->sync();
    }

    public function test_ignore_runner_escape_continues_without_asking(): void
    {
        $this->tokenPalsu();
        Http::fake([config('services.drunner.url').'/*' => Http::response('', 500)]);

        $m = $this->manajer(['metrics' => ['program' => ['x']]]);
        $m->method('build')->willReturn(false);
        $m->expects($this->once())->method('renderPlist')->willReturn(['path' => '/x', 'changed' => false]);

        $m->sync(null, false, false, false, true);
    }

    public function test_machine_without_runner_is_served_by_launchd_as_before(): void
    {
        // Fresh installs, CI and Docker images have no drunnerd; launchd/Supervisor stay the only daemon runners there.
        config(['services.drunner.token_path' => sys_get_temp_dir().'/drunner-test-token-missing-'.getmypid()]);
        Http::fake();

        $m = $this->manajer(['metrics' => ['program' => ['x']]]);
        $m->method('build')->willReturn(false);
        $m->expects($this->once())->method('renderPlist')->willReturn(['path' => '/x', 'changed' => false]);

        $m->sync();

        Http::assertNothingSent();
    }
}
