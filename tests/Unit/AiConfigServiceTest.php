<?php

namespace Tests\Unit;

use App\Models\Setting;
use App\Services\AiConfigService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/** Windows installs the CLI as claude.exe/claude.cmd and has no POSIX permission bits, so bare-name lookup plus is_executable() finds nothing there. */
class AiConfigServiceTest extends TestCase
{
    use RefreshDatabase;

    public function test_searched_folders_follow_windows_extensions(): void
    {
        $paths = app(AiConfigService::class)->providerStatus()['claude']['searched_paths'];

        if (PHP_OS_FAMILY === 'Windows') {
            $this->assertContains(
                rtrim((string) (getenv('USERPROFILE') ?: getenv('HOME')), '/\\').'/.local/bin/claude.exe',
                $paths,
                'installer resmi Claude Code di Windows menaruh claude.exe di ~/.local/bin'
            );
        } else {
            $this->assertContains('/usr/local/bin/claude', $paths);
        }
    }

    public function test_manual_binary_path_is_used_as_is(): void
    {
        $file = tempnam(sys_get_temp_dir(), 'claude');
        $this->assertNotFalse($file);

        Setting::updateOrCreate(['key' => 'ai'], ['value' => [
            'providers' => ['claude' => ['binary_path' => $file]],
        ]]);

        // On POSIX a temp file has no executable bit; the override is only valid after chmod.
        if (PHP_OS_FAMILY !== 'Windows') {
            chmod($file, 0o755);
        }

        $this->assertSame($file, app(AiConfigService::class)->binaryPath('claude'));

        @unlink($file);
    }
}
