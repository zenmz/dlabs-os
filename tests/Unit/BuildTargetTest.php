<?php

namespace Tests\Unit;

use App\Support\Daemon\BuildTarget;
use InvalidArgumentException;
use PHPUnit\Framework\TestCase;

class BuildTargetTest extends TestCase
{
    public function test_sasaran_tak_dikenal_ditolak(): void
    {
        foreach (['bukan-os', 'linux', 'linux-mips', 'freebsd-amd64', ''] as $buruk) {
            try {
                BuildTarget::dari($buruk);
                $this->fail("Sasaran \"{$buruk}\" seharusnya ditolak.");
            } catch (InvalidArgumentException) {
                $this->addToAssertionCount(1);
            }
        }
    }

    /**
     * `{CARGO_OUT}` HARUS berbeda antara native dan lintas-arch: cargo menaruh hasilnya di
     * `target/release` saat membangun untuk dirinya sendiri, tapi di `target/{triple}/release`
     * begitu `--target` dipakai. Menebak salah berarti langkah build "berhasil" lalu artefaknya
     * tak ada di tempat yang dicari `ready` — dan unit-nya mati dengan build failed.
     */
    public function test_cargo_out_mengikuti_native_atau_lintas(): void
    {
        $host = BuildTarget::host();

        $this->assertSame('target/release', $host->cargoOut($host));

        $lain = BuildTarget::dari('windows-amd64');
        $this->assertSame('target/x86_64-pc-windows-gnu/release', $lain->cargoOut($host));
    }

    public function test_exe_hanya_di_windows(): void
    {
        $this->assertSame('.exe', BuildTarget::dari('windows-amd64')->exe());
        $this->assertSame('', BuildTarget::dari('linux-arm64')->exe());
        $this->assertSame('', BuildTarget::dari('darwin-arm64')->exe());
    }

    /**
     * GOOS/GOARCH selalu ikut — itu yang membuat perintah `go build` di manifest
     * cross-compile tanpa satu huruf pun berubah. CARGO_BUILD_TARGET hanya saat lintas-arch:
     * menyetelnya untuk sasaran native memindahkan keluaran cargo ke subfolder triple, dan
     * perintah salin di manifest jadi menunjuk tempat yang salah.
     */
    public function test_env_go_selalu_ada_cargo_hanya_saat_lintas(): void
    {
        $host = BuildTarget::host();

        $envNative = $host->env($host);
        $this->assertSame($host->os, $envNative['GOOS']);
        $this->assertSame($host->arch, $envNative['GOARCH']);
        $this->assertArrayNotHasKey('CARGO_BUILD_TARGET', $envNative);

        $envLintas = BuildTarget::dari('windows-amd64')->env($host);
        $this->assertSame('windows', $envLintas['GOOS']);
        $this->assertSame('x86_64-pc-windows-gnu', $envLintas['CARGO_BUILD_TARGET']);
        $this->assertSame('x86_64-w64-mingw32-gcc', $envLintas['CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER']);
    }

    public function test_nama_artefak_memuat_sasaran(): void
    {
        $this->assertSame('linux-arm64', (string) BuildTarget::dari('linux-arm64'));
        $this->assertSame('windows-amd64', (string) BuildTarget::dari('Windows-AMD64'));
    }
}
