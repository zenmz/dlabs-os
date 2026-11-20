<?php

namespace Tests\Unit;

use App\Support\Daemon\BuildTarget;
use InvalidArgumentException;
use PHPUnit\Framework\TestCase;

class BuildTargetTest extends TestCase
{
    public function test_unknown_target_is_rejected(): void
    {
        foreach (['bukan-os', 'linux', 'linux-mips', 'freebsd-amd64', ''] as $buruk) {
            try {
                BuildTarget::fromSpec($buruk);
                $this->fail("Sasaran \"{$buruk}\" seharusnya ditolak.");
            } catch (InvalidArgumentException) {
                $this->addToAssertionCount(1);
            }
        }
    }

    // `{CARGO_OUT}` must differ between native and cross-arch: cargo uses `target/release` natively but `target/{triple}/release` with `--target`.
    public function test_cargo_out_follows_native_or_cross(): void
    {
        $host = BuildTarget::host();

        $this->assertSame('target/release', $host->cargoOut($host));

        $lain = BuildTarget::fromSpec('windows-amd64');
        $this->assertSame('target/x86_64-pc-windows-gnu/release', $lain->cargoOut($host));
    }

    public function test_exe_only_on_windows(): void
    {
        $this->assertSame('.exe', BuildTarget::fromSpec('windows-amd64')->exe());
        $this->assertSame('', BuildTarget::fromSpec('linux-arm64')->exe());
        $this->assertSame('', BuildTarget::fromSpec('darwin-arm64')->exe());
    }

    // GOOS/GOARCH always apply so manifest `go build` cross-compiles unchanged; CARGO_BUILD_TARGET only when cross-arch, or the copy command points at the wrong place.
    public function test_go_env_always_present_cargo_only_when_cross(): void
    {
        $host = BuildTarget::host();

        $envNative = $host->env($host);
        $this->assertSame($host->os, $envNative['GOOS']);
        $this->assertSame($host->arch, $envNative['GOARCH']);
        $this->assertArrayNotHasKey('CARGO_BUILD_TARGET', $envNative);

        $envLintas = BuildTarget::fromSpec('windows-amd64')->env($host);
        $this->assertSame('windows', $envLintas['GOOS']);
        $this->assertSame('x86_64-pc-windows-gnu', $envLintas['CARGO_BUILD_TARGET']);
        $this->assertSame('x86_64-w64-mingw32-gcc', $envLintas['CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER']);
    }

    public function test_artifact_name_contains_target(): void
    {
        $this->assertSame('linux-arm64', (string) BuildTarget::fromSpec('linux-arm64'));
        $this->assertSame('windows-amd64', (string) BuildTarget::fromSpec('Windows-AMD64'));
    }
}
