<?php

namespace Tests\Unit\Daemon;

use App\Support\Daemon\WindowsServiceManager;
use Illuminate\Support\Facades\Process;
use Tests\TestCase;

class WindowsServiceManagerTest extends TestCase
{
    private WindowsServiceManager $manager;

    private string $tempDir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->manager = new WindowsServiceManager;
        $this->tempDir = storage_path('daemons/_win-tasks');
    }

    protected function tearDown(): void
    {
        if (is_dir($this->tempDir)) {
            deleteTestDirectory($this->tempDir);
        }
        parent::tearDown();
    }

    public function test_unit_path_ends_with_cmd_in_win_tasks_folder(): void
    {
        $path = $this->manager->unitPath('p2p');

        $this->assertSame(storage_path('daemons/_win-tasks/p2p.cmd'), $path);
    }

    public function test_install_without_write_only_computes_changes(): void
    {
        $plan = [
            'program' => ['C:\\runtime\\p2pd.exe', '--addr', '127.0.0.1:3040'],
            'cwd' => 'C:\\dlabsos',
            'env' => ['P2P_PORT' => '3040'],
        ];

        $hasil = $this->manager->install('p2p', $plan, write: false);

        $this->assertTrue($hasil['changed']);
        $this->assertFileDoesNotExist($hasil['path']);
    }

    public function test_install_with_write_creates_cmd_wrapper_and_registers_task(): void
    {
        Process::fake([
            '*' => Process::result('', 0),
        ]);

        $plan = [
            'program' => ['C:\\runtime\\p2pd.exe', '--addr', '127.0.0.1:3040', 'arg dengan spasi'],
            'cwd' => 'C:\\dlabsos',
            'env' => ['VAR_A' => '123', 'VAR_B' => 'hello'],
        ];

        $hasil = $this->manager->install('p2p', $plan, write: true);

        $this->assertTrue($hasil['changed']);
        $this->assertFileExists($hasil['path']);

        $isi = file_get_contents($hasil['path']);
        $this->assertStringContainsString("@echo off\r\n", $isi);
        $this->assertStringContainsString('cd /d "C:\\dlabsos"', $isi);
        $this->assertStringContainsString('set "VAR_A=123"', $isi);
        $this->assertStringContainsString('set "VAR_B=hello"', $isi);
        $this->assertStringContainsString('"arg dengan spasi"', $isi);

        Process::assertRan(function ($process) {
            $command = is_array($process->command) ? implode(' ', $process->command) : $process->command;

            return str_contains($command, 'schtasks')
                && str_contains($command, '/Create')
                && str_contains($command, '/TN DLabsOS-Daemon-p2p')
                && str_contains($command, '/SC ONLOGON')
                && str_contains($command, '/RL LIMITED');
        });
    }

    public function test_installed_slugs_reads_all_cmd_in_folder(): void
    {
        if (! is_dir($this->tempDir)) {
            mkdir($this->tempDir, 0755, true);
        }

        file_put_contents($this->tempDir.'/p2p.cmd', '@echo off');
        file_put_contents($this->tempDir.'/metrics.cmd', '@echo off');
        file_put_contents($this->tempDir.'/bukan-unit.txt', 'abaikan');

        $slugs = $this->manager->installedSlugs();
        sort($slugs);

        $this->assertSame(['metrics', 'p2p'], $slugs);
    }

    public function test_bootstrap_and_remove_call_the_matching_schtasks(): void
    {
        Process::fake([
            '*' => Process::result('', 0),
        ]);

        if (! is_dir($this->tempDir)) {
            mkdir($this->tempDir, 0755, true);
        }
        $wrapper = $this->manager->unitPath('p2p');
        file_put_contents($wrapper, '@echo off');

        $this->manager->bootstrap('p2p', changed: true);

        Process::assertRan(function ($process) {
            $cmd = is_array($process->command) ? implode(' ', $process->command) : $process->command;

            return str_contains($cmd, 'schtasks') && str_contains($cmd, '/Run') && str_contains($cmd, '/TN DLabsOS-Daemon-p2p');
        });

        $this->manager->remove('p2p');

        Process::assertRan(function ($process) {
            $cmd = is_array($process->command) ? implode(' ', $process->command) : $process->command;

            return str_contains($cmd, 'schtasks') && str_contains($cmd, '/Delete') && str_contains($cmd, '/TN DLabsOS-Daemon-p2p');
        });
        $this->assertFileDoesNotExist($wrapper);
    }
}
