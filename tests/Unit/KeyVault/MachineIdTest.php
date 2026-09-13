<?php

namespace Tests\Unit\KeyVault;

use App\KeyVault\MachineId\LinuxMachineId;
use App\KeyVault\MachineId\MachineIdResolver;
use App\KeyVault\MachineId\MacOsMachineId;
use App\KeyVault\MachineId\WindowsMachineId;
use PHPUnit\Framework\TestCase;
use RuntimeException;

/**
 * macOS diuji via mock command runner (bukti implementasi bisa diverifikasi
 * nyata sudah dilakukan manual sesi ini via `ioreg` sungguhan di mesin ini).
 * Windows/Linux TIDAK bisa diverifikasi nyata di lingkungan macOS — diuji
 * via fixture output command/file yang sesuai format aslinya.
 */
class MachineIdTest extends TestCase
{
    public function test_macos_parse_ioreg_output_ambil_ioplatformuuid(): void
    {
        $fixture = <<<'IOREG'
+-o J316sAP  <class IOPlatformExpertDevice, id 0x100000210, registered, matched, active, busy 0 (0 ms), retain 12>
    {
      "IOPlatformSerialNumber" = "C02XXXXXJYW"
      "IOPlatformUUID" = "238785A5-EC1B-5503-B87F-14E029095AA6"
      "IOBusyInterest" = "IOCommand is not serializable"
    }
IOREG;

        $adapter = new MacOsMachineId(fn (string $cmd) => $fixture);

        $this->assertSame('darwin', $adapter->platformNamespace());
        $this->assertSame('238785A5-EC1B-5503-B87F-14E029095AA6', $adapter->current());
    }

    public function test_macos_gagal_kalau_uuid_tak_ditemukan_di_output(): void
    {
        $adapter = new MacOsMachineId(fn (string $cmd) => 'output tanpa IOPlatformUUID sama sekali');

        $this->expectException(RuntimeException::class);
        $adapter->current();
    }

    public function test_macos_gagal_kalau_command_gagal_dijalankan(): void
    {
        $adapter = new MacOsMachineId(fn (string $cmd) => null);

        $this->expectException(RuntimeException::class);
        $adapter->current();
    }

    public function test_windows_parse_reg_query_output_ambil_machineguid(): void
    {
        $fixture = <<<'REGQUERY'

HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Cryptography
    MachineGuid    REG_SZ    a1b2c3d4-e5f6-7890-abcd-ef1234567890

REGQUERY;

        $adapter = new WindowsMachineId(fn (string $cmd) => $fixture);

        $this->assertSame('windows', $adapter->platformNamespace());
        $this->assertSame('a1b2c3d4-e5f6-7890-abcd-ef1234567890', $adapter->current());
    }

    public function test_windows_gagal_kalau_machineguid_tak_ditemukan(): void
    {
        $adapter = new WindowsMachineId(fn (string $cmd) => 'ERROR: The system was unable to find the specified registry key.');

        $this->expectException(RuntimeException::class);
        $adapter->current();
    }

    public function test_linux_baca_etc_machine_id(): void
    {
        $adapter = new LinuxMachineId('/etc/machine-id', fn (string $path) => "b2c3d4e5f6a7890123456789abcdef0\n");

        $this->assertSame('linux', $adapter->platformNamespace());
        $this->assertSame('b2c3d4e5f6a7890123456789abcdef0', $adapter->current());
    }

    public function test_linux_gagal_kalau_file_kosong_atau_tak_ada(): void
    {
        $adapter = new LinuxMachineId('/etc/machine-id', fn (string $path) => null);

        $this->expectException(RuntimeException::class);
        $adapter->current();
    }

    public function test_normalized_id_gabung_namespace_platform_dan_lowercase_trim(): void
    {
        $adapter = new MacOsMachineId(fn (string $cmd) => '"IOPlatformUUID" = "  UPPER-CASE-ID-WITH-SPACES  "');

        $this->assertSame('darwin:upper-case-id-with-spaces', MachineIdResolver::normalizedId($adapter));
    }

    public function test_detect_picks_the_adapter_of_the_running_platform(): void
    {
        // detect() picks from PHP_OS_FAMILY, so what is guarded here is the match between the
        // platform CURRENTLY running the tests and the adapter chosen. Naming one adapter
        // literally makes this test report a healthy machine as broken the moment the repo runs
        // on another platform — which is exactly what the Windows port hit.
        $diharapkan = match (PHP_OS_FAMILY) {
            'Darwin' => MacOsMachineId::class,
            'Linux' => LinuxMachineId::class,
            'Windows' => WindowsMachineId::class,
            default => null,
        };

        if ($diharapkan === null) {
            $this->markTestSkipped('Platform '.PHP_OS_FAMILY.' tak punya adapter machine-id.');
        }

        $this->assertInstanceOf($diharapkan, MachineIdResolver::detect());
    }
}
