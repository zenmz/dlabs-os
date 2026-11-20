<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use Tests\TestCase;

/** The build timeout is enforced in PHP and in Go; a mismatch makes one side give up first. */
class DaemonBuildTimeoutParityTest extends TestCase
{
    public function test_php_and_go_build_timeouts_match(): void
    {
        $go = base_path('daemons/drunner/build/build.go');
        $this->assertFileExists($go);

        $cocok = preg_match(
            '/const\s+PerCommandTimeout\s*=\s*(\d+)\s*\*\s*time\.Second/',
            file_get_contents($go),
            $m,
        );

        $this->assertSame(1, $cocok, 'PerCommandTimeout not readable in build.go; if its shape changes, update this guard too.');
        $this->assertSame(
            DaemonManager::BUILD_TIMEOUT_SECONDS,
            (int) $m[1],
            'PHP and Go build timeouts must match; shifting one makes the two build paths give up at different points.'
        );
    }
}
